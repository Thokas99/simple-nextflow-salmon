use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand};
use sns::doctor::inspect;
use sns::reference::{DEFAULT_BASE_URL, DEFAULT_STALL_TIMEOUT, IndexOptions, index};
use sns::run::{Input, RunOptions, StepReport, Tools, aggregate, load_sheet, quant, run};
use sns::samplesheet::{Naming, build_rows, find_fastqs, write_csv, write_csv_file};
use sns::slurm::{SlurmOptions, write_scripts};

#[derive(Parser)]
#[command(version, about = "Paired-end bulk RNA-seq quantification with Salmon")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a lane-aware samplesheet from FASTQs, or validate an edited samplesheet
    Samplesheet {
        /// FASTQ directory to scan, or CSV samplesheet when --check is set
        fastq_dir: PathBuf,
        #[arg(short, long, default_value = "samplesheet.csv")]
        out: PathBuf,
        #[arg(long, value_enum, default_value = "auto")]
        fastq_naming: Naming,
        /// Treat detected lanes as separate samples
        #[arg(long)]
        lanes_as_samples: bool,
        /// Print the CSV without writing it
        #[arg(long)]
        dry_run: bool,
        /// Replace an existing output samplesheet
        #[arg(long)]
        overwrite: bool,
        /// Validate an existing samplesheet CSV instead of generating one
        #[arg(long, conflicts_with_all = ["out", "fastq_naming", "lanes_as_samples", "dry_run", "overwrite"])]
        check: bool,
    },
    /// Build (or reuse) the immutable full-decoy Salmon index for a GENCODE release
    Index(ReferenceArgs),
    /// Quantify paired-end samples end to end, resuming at the first step whose inputs changed
    Run(Box<RunArgs>),
    /// FastQC, fasterp and Salmon for one sample, against an index built by `sns index` (a Slurm array task)
    Quant {
        /// Sample ID, as in the samplesheet
        #[arg(long)]
        sample: String,
        #[command(flatten)]
        run: Box<RunArgs>,
    },
    /// tximport, summaries, metrics, MultiQC and provenance, once every sample has been through `sns quant`
    Aggregate(Box<RunArgs>),
    /// Write sbatch scripts: index job, quantification array, aggregation (submit with the printed submit.sh)
    Slurm {
        #[command(flatten)]
        run: Box<RunArgs>,
        #[command(flatten)]
        slurm: SlurmOptions,
    },
    /// Show tool versions, cores, memory, file limits and the environment; exit 1 if a tool is missing
    Doctor {
        /// Salmon executable
        #[arg(long, default_value = "salmon")]
        salmon: PathBuf,
        #[command(flatten)]
        tools: ToolArgs,
    },
}

/// The pipeline input and options shared by `run`, `quant`, `aggregate` and `slurm`.
#[derive(Args)]
struct RunArgs {
    /// CSV with sample,fastq_1,fastq_2 (repeated sample IDs group technical lanes)
    #[arg(long, conflicts_with = "fastq_dir", required_unless_present = "fastq_dir")]
    samplesheet: Option<PathBuf>,
    /// Directory searched recursively for paired FASTQs
    #[arg(long)]
    fastq_dir: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = Naming::Auto)]
    fastq_naming: Naming,
    #[arg(long, default_value = "results")]
    outdir: PathBuf,
    /// Salmon library type: A or a paired-end code such as ISR
    #[arg(long, default_value = "A")]
    lib_type: String,
    /// Trim adapters with fasterp and quantify the trimmed reads (default: QC only)
    #[arg(long)]
    trim: bool,
    /// Rerun every step, ignoring done markers
    #[arg(long)]
    force: bool,
    #[command(flatten)]
    reference: ReferenceArgs,
    #[command(flatten)]
    tools: ToolArgs,
}

impl RunArgs {
    fn into_options(self) -> Result<RunOptions> {
        let input = match (self.samplesheet, self.fastq_dir) {
            (Some(sheet), None) => Input::Samplesheet(sheet),
            (None, Some(dir)) => Input::FastqDir(dir, self.fastq_naming),
            _ => bail!("give exactly one of --samplesheet and --fastq-dir"),
        };
        Ok(RunOptions {
            input,
            outdir: self.outdir,
            index: self.reference.into_options(),
            tools: self.tools.into_tools(),
            lib_type: self.lib_type,
            trim: self.trim,
            force: self.force,
            command: std::env::args().collect(),
        })
    }
}

fn report(reports: &[StepReport], outdir: &Path) {
    let ran = reports.iter().filter(|r| r.ran).count();
    eprintln!("{ran} step(s) ran, {} skipped; results in {}", reports.len() - ran, outdir.display());
}

/// Executables other than Salmon.
#[derive(Args)]
struct ToolArgs {
    #[arg(long, default_value = "fastqc")]
    fastqc: PathBuf,
    #[arg(long, default_value = "fasterp")]
    fasterp: PathBuf,
    #[arg(long, default_value = "multiqc")]
    multiqc: PathBuf,
    #[arg(long, default_value = "Rscript")]
    rscript: PathBuf,
}

impl ToolArgs {
    fn into_tools(self) -> Tools {
        Tools { fastqc: self.fastqc, fasterp: self.fasterp, multiqc: self.multiqc, rscript: self.rscript }
    }
}

#[derive(Args)]
struct ReferenceArgs {
    #[arg(long, default_value = "reference/GRCh38_GENCODE/raw")]
    reference_dir: PathBuf,
    /// Cache root [default: <reference-dir parent>/derived]
    #[arg(long)]
    cache_dir: Option<PathBuf>,
    #[arg(long, default_value_t = 50)]
    gencode_release: u32,
    #[arg(long, default_value_t = 14)]
    genome_patch: u32,
    #[arg(short = 'k', long, default_value_t = 31)]
    salmon_k: u32,
    /// Threads for Salmon and the QC tools
    #[arg(short, long, default_value_t = 8)]
    threads: usize,
    /// Salmon executable
    #[arg(long, default_value = "salmon")]
    salmon: PathBuf,
    /// Download missing GENCODE files, verified against MD5SUMS
    #[arg(long)]
    download: bool,
    #[arg(long, default_value = DEFAULT_BASE_URL, hide = true)]
    base_url: String,
}

impl ReferenceArgs {
    fn into_options(self) -> IndexOptions {
        let cache_dir =
            self.cache_dir.unwrap_or_else(|| self.reference_dir.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).join("derived"));
        IndexOptions {
            reference_dir: self.reference_dir,
            cache_dir,
            gencode_release: self.gencode_release,
            genome_patch: self.genome_patch,
            salmon_k: self.salmon_k,
            threads: self.threads,
            salmon: self.salmon,
            download: self.download,
            base_url: self.base_url,
            stall_timeout: DEFAULT_STALL_TIMEOUT,
        }
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Samplesheet { fastq_dir, out, fastq_naming, lanes_as_samples, dry_run, overwrite, check } => {
            if check {
                let launch_dir = std::env::current_dir()?;
                let sheet = sns::validate::validate(&fastq_dir, &launch_dir)?;
                let samples = sheet.biological_samples();
                println!(
                    "Validated {samples} {} and {} FASTQ pairs. Next: sns run --samplesheet '{}'",
                    if samples == 1 { "sample" } else { "samples" },
                    sheet.fastq_pairs(),
                    fastq_dir.to_string_lossy().replace('\'', "'\\''")
                );
                return Ok(());
            }
            if !fastq_dir.is_dir() {
                bail!("FASTQ directory does not exist: {}", fastq_dir.display());
            }
            let fastqs = find_fastqs(&fastq_dir, fastq_naming)?;
            if fastqs.is_empty() {
                bail!("no FASTQ files found under: {}", fastq_dir.display());
            }
            let rows = build_rows(&fastqs, lanes_as_samples)?;
            let destination = if dry_run {
                write_csv(&rows, io::stdout().lock())?;
                "dry-run (not written)".to_string()
            } else {
                write_csv_file(&rows, &out, overwrite)?;
                std::path::absolute(&out)?.display().to_string()
            };
            let mut counts = HashMap::new();
            for row in &rows {
                *counts.entry(row.sample.as_str()).or_insert(0usize) += 1;
            }
            let technical = counts.values().filter(|n| **n > 1).count();
            eprintln!("Biological samples: {}; FASTQ pairs: {}; technical-replicate samples: {technical}; output: {destination}", counts.len(), rows.len());
        }
        Command::Index(reference) => {
            let outcome = index(&reference.into_options())?;
            let status = if outcome.reused {
                "Reusing exact reference cache"
            } else if outcome.index_reused {
                "Reusing Salmon index for new reference cache"
            } else {
                "Built reference cache"
            };
            eprintln!("{status} {} (SHA-256 computed for {} file(s))", outcome.key, outcome.hashed_files);
            println!("{}", outcome.cache_dir.display());
        }
        Command::Run(args) => {
            let opts = args.into_options()?;
            report(&run(&opts)?, &opts.outdir);
        }
        Command::Quant { sample, run: args } => {
            let opts = args.into_options()?;
            report(&quant(&opts, &sample)?, &opts.outdir);
        }
        Command::Aggregate(args) => {
            let opts = args.into_options()?;
            report(&aggregate(&opts)?, &opts.outdir);
        }
        Command::Slurm { run: args, slurm } => {
            let opts = args.into_options()?;
            let sheet = load_sheet(&opts, None)?;
            let submit = write_scripts(&opts, &sheet, &slurm)?;
            eprintln!("{} sample(s); scripts in {}", sheet.biological_samples(), submit.parent().expect("submit script has a parent").display());
            println!("{}", submit.display());
        }
        Command::Doctor { salmon, tools } => {
            let report = inspect(&salmon, &tools.into_tools());
            print!("{}", report.render());
            let missing = report.missing();
            if !missing.is_empty() {
                eprintln!("\nmissing: {}", missing.join(", "));
                std::process::exit(1);
            }
        }
    }
    Ok(())
}
