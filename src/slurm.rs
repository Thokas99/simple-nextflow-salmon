//! `sns slurm`: sbatch scripts for the index, the per-sample quantification array and the aggregation.
//!
//! The array job id only exists at submission, so `submit.sh` chains the jobs with
//! `sbatch --parsable --dependency=afterok:`; nothing is submitted from here. The scripts call `sns` on
//! PATH, or `apptainer exec <sif> sns` with `--sif`, never this binary's own path (meaningless inside
//! a container). Every path is made absolute and the jobs start in the launch directory, because
//! relative FASTQ paths in a samplesheet are resolved against it.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf, absolute};

use anyhow::{Result, bail};
use clap::Args;

use crate::reference::IndexOptions;
use crate::run::RunOptions;
use crate::samplesheet::write_csv_file;
use crate::validate::Sheet;

/// `aggregate` runs R and MultiQC once; it does not need the cores of the quantification.
const AGGREGATE_CPUS: usize = 2;

#[derive(Args)]
pub struct SlurmOptions {
    /// Where the scripts, the sample list and the job logs go
    #[arg(long, default_value = "slurm")]
    pub slurm_dir: PathBuf,
    /// Run the tools as `apptainer exec <SIF> ...` (default: `sns` and the tools are on PATH)
    #[arg(long)]
    pub sif: Option<PathBuf>,
    #[arg(long)]
    pub partition: Option<String>,
    #[arg(long)]
    pub account: Option<String>,
    /// Memory of the index job (the full human index was built with 32 GB in v0.6)
    #[arg(long, default_value = "64G")]
    pub index_mem: String,
    #[arg(long, default_value = "24:00:00")]
    pub index_time: String,
    /// Memory of each quantification task
    #[arg(long, default_value = "32G")]
    pub quant_mem: String,
    #[arg(long, default_value = "12:00:00")]
    pub quant_time: String,
    #[arg(long, default_value = "16G")]
    pub aggregate_mem: String,
    #[arg(long, default_value = "04:00:00")]
    pub aggregate_time: String,
}

/// Single-quote `text` for a POSIX shell (and for an `#SBATCH` line) unless it is plainly safe.
fn quote(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "_./-+@:,=%".contains(c)) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

fn abs(path: &Path) -> Result<String> {
    Ok(quote(&absolute(path)?.to_string_lossy()))
}

/// Flags of `sns index`; they are also accepted by `quant` and `aggregate`.
fn reference_flags(i: &IndexOptions) -> Result<Vec<String>> {
    Ok(vec![
        "--reference-dir".into(),
        abs(&i.reference_dir)?,
        "--cache-dir".into(),
        abs(&i.cache_dir)?,
        "--gencode-release".into(),
        i.gencode_release.to_string(),
        "--genome-patch".into(),
        i.genome_patch.to_string(),
        "-k".into(),
        i.salmon_k.to_string(),
        "--salmon".into(),
        quote(&i.salmon.to_string_lossy()),
    ])
}

/// Flags shared by `sns quant` and `sns aggregate`.
fn run_flags(run: &RunOptions) -> Result<Vec<String>> {
    let t = &run.tools;
    let mut flags = vec!["--outdir".into(), abs(&run.outdir)?, "--lib-type".into(), quote(&run.lib_type)];
    for (flag, tool) in [("--fastqc", &t.fastqc), ("--fasterp", &t.fasterp), ("--multiqc", &t.multiqc), ("--rscript", &t.rscript)] {
        flags.extend([flag.into(), quote(&tool.to_string_lossy())]);
    }
    if run.trim {
        flags.push("--trim".into());
    }
    flags.extend(reference_flags(&run.index)?);
    Ok(flags)
}

/// Write an independent snapshot and its scripts; returns the path of `submit.sh`.
pub fn write_scripts(run: &RunOptions, sheet: &Sheet, opts: &SlurmOptions) -> Result<PathBuf> {
    if sheet.samples.is_empty() {
        bail!("the input has no samples");
    }
    fs::create_dir_all(&opts.slurm_dir)?;
    let root = fs::canonicalize(&opts.slurm_dir)?;
    let generations = root.join("generations");
    fs::create_dir_all(&generations)?;
    let generation = tempfile::Builder::new().prefix("run-").tempdir_in(generations)?;
    let dir = generation.path();
    let sample_dir = dir.join("samples");
    fs::create_dir(&sample_dir)?;
    write_csv_file(&sheet.rows, &dir.join("samplesheet.csv"), false)?;
    for rows in sheet.rows.chunk_by(|a, b| a.sample == b.sample) {
        write_csv_file(rows, &sample_dir.join(format!("{}.csv", rows[0].sample)), false)?;
    }
    let samples: Vec<&str> = sheet.samples.iter().map(|sample| sample.sample.as_str()).collect();
    let (launch_dir, d) = (quote(&std::env::current_dir()?.to_string_lossy()), |name: &str| quote(&dir.join(name).to_string_lossy()));
    let sns = match &opts.sif {
        Some(sif) => format!("apptainer exec {} sns", abs(sif)?),
        None => "sns".into(),
    };
    let threads = run.index.threads;
    let header = |name: &str, cpus: usize, mem: &str, time: &str, log: &str, extra: &str| {
        let mut h = format!(
            "#!/bin/bash\n#SBATCH --job-name=sns-{name}\n#SBATCH --chdir={launch_dir}\n#SBATCH --cpus-per-task={cpus}\n#SBATCH --mem={}\n#SBATCH --time={}\n#SBATCH --output={}\n",
            quote(mem),
            quote(time),
            d(log)
        );
        if let Some(p) = &opts.partition {
            h += &format!("#SBATCH --partition={}\n", quote(p));
        }
        if let Some(a) = &opts.account {
            h += &format!("#SBATCH --account={}\n", quote(a));
        }
        h + extra + "set -euo pipefail\n"
    };
    let reference = reference_flags(&run.index)?.join(" ");
    let download = if run.index.download { " --download" } else { "" };
    let flags = run_flags(run)?.join(" ");
    let full_flags = format!("--samplesheet {} {flags}", d("samplesheet.csv"));
    let quant_flags = format!("--samplesheet {}/\"$sample\".csv {flags}", d("samples"));

    let index = header("index", threads, &opts.index_mem, &opts.index_time, "index-%j.log", "")
        + &format!("{sns} index {reference}{download} --threads \"$SLURM_CPUS_PER_TASK\"\n");

    // Sample names are validated as `[A-Za-z0-9._-]`, so the roster can be read line by line.
    fs::write(dir.join("samples.txt"), samples.join("\n") + "\n")?;
    let bind = if opts.sif.is_some() {
        "if [ -n \"${LOCALSCRATCH:-}\" ]; then export APPTAINER_BIND=\"${APPTAINER_BIND:+$APPTAINER_BIND,}$LOCALSCRATCH\"; fi\n"
    } else {
        ""
    };
    let quant = header("quant", threads, &opts.quant_mem, &opts.quant_time, "quant-%A_%a.log", &format!("#SBATCH --array=1-{}\n", samples.len()))
        + &format!(
            "sample=$(sed -n \"${{SLURM_ARRAY_TASK_ID}}p\" {})\n[ -n \"$sample\" ] || {{ echo \"no sample for array task $SLURM_ARRAY_TASK_ID\" >&2; exit 1; }}\n{bind}{sns} quant --sample \"$sample\" {quant_flags} --threads \"$SLURM_CPUS_PER_TASK\"\n",
            d("samples.txt")
        );

    let aggregate = header("aggregate", AGGREGATE_CPUS, &opts.aggregate_mem, &opts.aggregate_time, "aggregate-%j.log", "")
        + &format!("{sns} aggregate {full_flags} --threads \"$SLURM_CPUS_PER_TASK\"\n");

    let submit = format!(
        "#!/bin/sh\nset -eu\n\
         idx=$(sbatch --parsable {i}); idx=${{idx%%;*}}\n\
         arr=$(sbatch --parsable --dependency=afterok:\"$idx\" {q}); arr=${{arr%%;*}}\n\
         agg=$(sbatch --parsable --dependency=afterok:\"$arr\" {a}); agg=${{agg%%;*}}\n\
         echo \"index $idx, quant array $arr, aggregate $agg\"\n",
        i = d("index.sbatch"),
        q = d("quant.sbatch"),
        a = d("aggregate.sbatch")
    );
    for (name, text) in [("index.sbatch", index), ("quant.sbatch", quant), ("aggregate.sbatch", aggregate), ("submit.sh", submit)] {
        fs::write(dir.join(name), text)?;
    }
    fs::set_permissions(dir.join("submit.sh"), fs::Permissions::from_mode(0o755))?;
    Ok(generation.keep().join("submit.sh"))
}
