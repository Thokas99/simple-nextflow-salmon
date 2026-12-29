//! `sns run`: validate, per-lane QC, Salmon, tximport, summaries and MultiQC, with step-level resume.
//!
//! `sns quant --sample S` does the per-sample part (FastQC, fasterp, Salmon) and `sns aggregate` the
//! cross-sample part. Both go through the same code as `run`, so the step hashes are identical and
//! a `run` after `quant` + `aggregate` skips everything. `aggregate` replays the per-sample steps in
//! verify-only mode: it recomputes their hashes and never runs them.
//!
//! Every step writes into a temporary directory, which is renamed to its final place and then
//! followed by a done marker (`<outdir>/.sns/steps/<key>.json`). A step is skipped when its marker
//! hash equals the hash of its current inputs: input files (path, size, mtime), parameters, tool
//! versions, embedded scripts and the hashes of the steps it consumes. A step that fails leaves no
//! output and no marker, so the next run resumes there. All tools run from argv vectors.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use anyhow::{Context, Result, anyhow, bail, ensure};
use regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::doctor::{R_PACKAGES, environment, r_package_versions, resolve, tool_version};
use crate::metrics::export_metrics;
use crate::provenance::{self, Facts};
use crate::reference::{IndexOptions, IndexOutcome, hex, index, locate, run_logged};
use crate::samplesheet::{Naming, write_csv_file};
use crate::validate::{Sheet, discover, discover_sample, validate, validate_sample};

const TXIMPORT_R: &str = include_str!("../scripts/tximport_gene_summary.R");
const SUMMARY_R: &str = include_str!("../scripts/estimated_count_summary.R");
const MULTIQC_CONFIG: &str = include_str!("../conf/multiqc_config.yml");
/// Threads given to one FastQC or fasterp task; the `--threads` budget is divided by this.
const TOOL_THREADS: usize = 2;

pub enum Input {
    Samplesheet(PathBuf),
    FastqDir(PathBuf, Naming),
}

/// Executables other than Salmon (which comes from [`IndexOptions::salmon`]).
pub struct Tools {
    pub fastqc: PathBuf,
    pub fasterp: PathBuf,
    pub multiqc: PathBuf,
    pub rscript: PathBuf,
}

impl Default for Tools {
    fn default() -> Self {
        Self { fastqc: "fastqc".into(), fasterp: "fasterp".into(), multiqc: "multiqc".into(), rscript: "Rscript".into() }
    }
}

pub struct RunOptions {
    pub input: Input,
    pub outdir: PathBuf,
    pub index: IndexOptions,
    pub tools: Tools,
    pub lib_type: String,
    pub trim: bool,
    pub force: bool,
    /// The command line, recorded in the provenance.
    pub command: Vec<String>,
}

#[derive(Debug)]
pub struct StepReport {
    pub step: String,
    pub ran: bool,
}

#[derive(Clone)]
struct Done {
    hash: String,
    dir: PathBuf,
}

struct Engine {
    root: PathBuf,
    force: bool,
    /// Never run a step: report the ones without a matching done marker in `missing` (`sns aggregate`).
    verify: bool,
    missing: Mutex<Vec<String>>,
    reports: Mutex<Vec<StepReport>>,
}

fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    hex(Sha256::digest(data))
}

/// `path|size|mtime`: what identifies an input file without reading it.
fn fingerprint(path: &Path) -> Result<String> {
    let meta = fs::metadata(path).with_context(|| format!("cannot stat {}", path.display()))?;
    Ok(format!("{}|{}|{}.{:09}", fs::canonicalize(path)?.display(), meta.len(), meta.mtime(), meta.mtime_nsec()))
}

impl Engine {
    fn key(rel: &str) -> String {
        rel.replace('/', "__")
    }

    /// Run `work` (given an empty temporary directory) unless the marker for `rel` already holds
    /// the hash of `parts`. Returns the final directory and the hash downstream steps depend on.
    fn step(&self, rel: &str, parts: &[String], work: impl FnOnce(&Path) -> Result<()>) -> Result<Done> {
        self.step_with_legacy_index(rel, parts, None, work)
    }

    fn step_with_legacy_index(&self, rel: &str, parts: &[String], reference: Option<&IndexOutcome>, work: impl FnOnce(&Path) -> Result<()>) -> Result<Done> {
        let hash = sha256_hex(format!("{rel}\0{}", parts.join("\0")));
        let (final_dir, marker) = (self.root.join(rel), self.root.join(".sns/steps").join(format!("{}.json", Self::key(rel))));
        if self.verify {
            eprintln!("Checking: {rel}");
        }
        let marker_value = fs::read(&marker).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let current = marker_value.as_ref().and_then(|v| v["hash"].as_str().map(String::from));
        let exact = current.as_deref() == Some(hash.as_str());
        let legacy_hash = if exact {
            None
        } else {
            marker_value.as_ref().and_then(|marker| {
                let old_hash = marker["hash"].as_str()?;
                let values = marker["inputs"].as_array()?;
                if values.len() != parts.len() || values.len() <= 3 {
                    return None;
                }
                let old_parts: Vec<&str> = values.iter().map(Value::as_str).collect::<Option<_>>()?;
                if old_hash != sha256_hex(format!("{rel}\0{}", old_parts.join("\0")))
                    || old_parts.iter().enumerate().any(|(i, old)| i != 3 && *old != parts[i])
                    || !reference?.matches_legacy_key(old_parts[3])
                {
                    return None;
                }
                Some(old_hash.to_string())
            })
        };
        let done = final_dir.is_dir() && (exact || legacy_hash.is_some());
        let skip = done && (self.verify || !self.force);
        self.reports.lock().unwrap().push(StepReport { step: rel.into(), ran: !skip && !self.verify });
        if self.verify && !done {
            self.missing.lock().unwrap().push(rel.into());
        }
        if self.verify {
            eprintln!("{}: {rel}", if done { "Verified" } else { "Missing" });
        } else if skip {
            eprintln!("Skipped: {rel}");
        }
        if skip || self.verify {
            return Ok(Done { hash: legacy_hash.unwrap_or(hash), dir: final_dir });
        }
        let tmp = self.root.join(".sns/tmp").join(format!("{}.{}", Self::key(rel), std::process::id()));
        eprintln!("Running: {rel}");
        let result = (|| -> Result<Done> {
            let _ = fs::remove_dir_all(&tmp);
            fs::create_dir_all(&tmp)?;
            work(&tmp)?;
            // Marker first, so an interruption between here and the rename leaves a rerun, not a stale hit.
            let _ = fs::remove_file(&marker);
            if final_dir.exists() {
                fs::remove_dir_all(&final_dir)?;
            }
            fs::create_dir_all(final_dir.parent().unwrap())?;
            fs::rename(&tmp, &final_dir)?;
            fs::create_dir_all(marker.parent().unwrap())?;
            let pending = marker.with_extension("tmp");
            fs::write(&pending, serde_json::to_vec_pretty(&serde_json::json!({ "step": rel, "hash": hash, "inputs": parts }))?)?;
            fs::rename(&pending, &marker)?;
            Ok(Done { hash, dir: final_dir })
        })()
        .with_context(|| format!("step '{rel}' failed"));
        match result {
            Ok(done) => {
                eprintln!("Finished: {rel}");
                Ok(done)
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp);
                eprintln!("Failed: {rel}");
                Err(e)
            }
        }
    }

    /// Run a tool with its output captured in `.sns/logs/<key>.log`; the log tail is in the error.
    fn tool(&self, rel: &str, cmd: &mut Command) -> Result<()> {
        run_logged(cmd, &self.root.join(".sns/logs").join(format!("{}.log", Self::key(rel))))
    }
}

/// Run `jobs` on at most `limit` threads, stopping early on the first error. Results keep job order.
fn parallel<'a, T: Send>(jobs: Vec<Box<dyn FnOnce() -> Result<T> + Send + 'a>>, limit: usize) -> Result<Vec<T>> {
    let total = jobs.len();
    let queue = Mutex::new(jobs.into_iter().enumerate().collect::<VecDeque<_>>());
    let results: Mutex<Vec<Option<T>>> = Mutex::new((0..total).map(|_| None).collect());
    let (failed, first_error) = (AtomicBool::new(false), Mutex::new(None));
    thread::scope(|scope| {
        for _ in 0..limit.clamp(1, total.max(1)) {
            scope.spawn(|| {
                while !failed.load(Ordering::SeqCst) {
                    let Some((index, job)) = queue.lock().unwrap().pop_front() else { break };
                    match job() {
                        Ok(value) => results.lock().unwrap()[index] = Some(value),
                        Err(e) => {
                            failed.store(true, Ordering::SeqCst);
                            first_error.lock().unwrap().get_or_insert(e);
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = first_error.into_inner().unwrap() {
        return Err(e);
    }
    Ok(results.into_inner().unwrap().into_iter().map(|r| r.expect("every job finished")).collect())
}

struct Lane {
    title: String,
    r1: PathBuf,
    r2: PathBuf,
    fp1: String,
    fp2: String,
}

fn simple_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().split('.').next().unwrap_or_default().to_string()
}

fn matching_files(dir: &Path, needle: &str) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> =
        fs::read_dir(dir)?.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains(needle))).collect();
    files.sort();
    Ok(files)
}

/// MultiQC 1.35 needs a summary-first JSON with a `command` field to recognise fasterp reports.
fn make_fasterp_json_multiqc_compatible(path: &Path, title: &str) -> Result<()> {
    let report: Map<String, Value> = serde_json::from_slice(&fs::read(path)?).with_context(|| format!("fasterp wrote invalid JSON: {}", path.display()))?;
    let mut compatible = Map::new();
    compatible.insert("summary".into(), report.get("summary").cloned().ok_or_else(|| anyhow!("fasterp JSON has no 'summary': {}", path.display()))?);
    compatible.insert("command".into(), Value::String(format!("fasterp -R {title}")));
    for (key, value) in report {
        if key != "summary" && key != "command" {
            compatible.insert(key, value);
        }
    }
    fs::write(path, serde_json::to_string_pretty(&Value::Object(compatible))? + "\n")?;
    Ok(())
}

/// Which part of the pipeline a command runs.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    All,
    /// One sample's QC and Salmon, with the index copied to `$LOCALSCRATCH` when it is set.
    Quant,
    Aggregate,
}

struct Ctx<'a> {
    opts: &'a RunOptions,
    stage: Stage,
    sheet: Sheet,
    root: PathBuf,
    engine: Engine,
    versions: Versions,
    aggregate_versions: Option<AggregateVersions>,
    r_packages: BTreeMap<String, String>,
    reference: IndexOutcome,
    /// Lane order is the validator's sorted order; nothing downstream may reorder it.
    per_sample: Vec<(String, Vec<Lane>)>,
}

struct Versions {
    salmon: String,
    fastqc: String,
    fasterp: String,
}

struct AggregateVersions {
    multiqc: String,
    r: String,
}

/// Per-lane QC steps (one per lane, in lane order) and one Salmon step per sample.
struct Quant {
    fastqc: Vec<Done>,
    fasterp: Vec<Done>,
    salmon: Vec<Done>,
}

fn load_sheet(opts: &RunOptions, only: Option<&str>) -> Result<Sheet> {
    if !Regex::new(r"^(A|[IU][SFUO][RFUO])$").expect("static regex").is_match(&opts.lib_type) {
        bail!("--lib-type '{}' is invalid; use A or a Salmon paired-end library code", opts.lib_type);
    }
    let launch_dir = std::env::current_dir()?;
    match &opts.input {
        Input::Samplesheet(path) => match only {
            Some(sample) => validate_sample(path, &launch_dir, sample),
            None => validate(path, &launch_dir),
        },
        Input::FastqDir(dir, naming) => match only {
            Some(sample) => discover_sample(dir, *naming, sample),
            None => discover(dir, *naming),
        },
    }
}

/// The biological samples of the input, in sheet order (for `sns slurm`).
pub fn samples(opts: &RunOptions) -> Result<Vec<String>> {
    Ok(load_sheet(opts, None)?.samples.into_iter().map(|s| s.sample).collect())
}

fn start<'a>(opts: &'a RunOptions, stage: Stage, only: Option<&str>) -> Result<Ctx<'a>> {
    let sheet = load_sheet(opts, only)?;
    if let Some(only) = only
        && !sheet.samples.iter().any(|s| s.sample == only)
    {
        let known: Vec<&str> = sheet.samples.iter().map(|s| s.sample.as_str()).collect();
        bail!("sample '{only}' is not in the input; samples: {}", known.join(", "));
    }
    fs::create_dir_all(&opts.outdir)?;
    let root = fs::canonicalize(&opts.outdir)?;
    let engine =
        Engine { root: root.clone(), force: opts.force, verify: stage == Stage::Aggregate, missing: Mutex::new(Vec::new()), reports: Mutex::new(Vec::new()) };

    let tools = &opts.tools;
    let versions = Versions { salmon: tool_version(&opts.index.salmon)?, fastqc: tool_version(&tools.fastqc)?, fasterp: tool_version(&tools.fasterp)? };
    let (aggregate_versions, r_packages) = if matches!(stage, Stage::All | Stage::Aggregate) {
        let aggregate_versions = AggregateVersions { multiqc: tool_version(&tools.multiqc)?, r: tool_version(&tools.rscript)? };
        let found = r_package_versions(&tools.rscript, &R_PACKAGES)?;
        let absent: Vec<&str> = found.iter().filter(|(_, v)| v.is_none()).map(|(p, _)| p.as_str()).collect();
        if !absent.is_empty() {
            bail!("R package(s) not installed for {}: {}", tools.rscript.display(), absent.join(", "));
        }
        let r_packages: BTreeMap<String, String> = found.into_iter().filter_map(|(p, v)| v.map(|v| (p, v))).collect();
        (Some(aggregate_versions), r_packages)
    } else {
        (None, BTreeMap::new())
    };

    // Array tasks and `aggregate` use the finished index; only `run` may build it.
    let reference = if stage == Stage::All { index(&opts.index)? } else { locate(&opts.index)? };

    let mut per_sample: Vec<(String, Vec<Lane>)> = Vec::new();
    for sample in sheet.samples.iter().filter(|s| only.is_none_or(|o| o == s.sample)) {
        let mut lanes = Vec::new();
        for (r1, r2) in sample.fastq_1.iter().zip(&sample.fastq_2) {
            lanes.push(Lane {
                title: format!("{}_{}", sample.sample, simple_name(r1)),
                r1: r1.clone(),
                r2: r2.clone(),
                fp1: fingerprint(r1)?,
                fp2: fingerprint(r2)?,
            });
        }
        per_sample.push((sample.sample.clone(), lanes));
    }
    Ok(Ctx { opts, stage, sheet, root, engine, versions, aggregate_versions, r_packages, reference, per_sample })
}

/// FastQC and fasterp for every lane, then Salmon per sample.
fn quant_steps(cx: &Ctx) -> Result<Quant> {
    let (opts, engine) = (cx.opts, &cx.engine);
    let (tools, salmon, reference) = (&opts.tools, &opts.index.salmon, &cx.reference);
    let (salmon_v, fastqc_v, fasterp_v) = (&cx.versions.salmon, &cx.versions.fastqc, &cx.versions.fasterp);
    let index_dir = reference.cache_dir.join("salmon_index");
    let per_sample = &cx.per_sample;

    // FastQC and fasterp, one task per lane, at most `threads / TOOL_THREADS` at a time.
    let lanes: Vec<&Lane> = per_sample.iter().flat_map(|(_, l)| l).collect();
    let (engine_ref, trim) = (engine, opts.trim);
    let mut jobs: Vec<Box<dyn FnOnce() -> Result<Done> + Send + '_>> = Vec::new();
    for lane in &lanes {
        let parts = ["fastqc".into(), fastqc_v.clone(), lane.fp1.clone(), lane.fp2.clone()];
        jobs.push(Box::new(move || {
            engine_ref.step(&format!("qc/fastqc/{}", lane.title), &parts, |tmp| {
                engine_ref.tool(
                    &format!("qc/fastqc/{}", lane.title),
                    Command::new(&tools.fastqc).args(["--threads", &TOOL_THREADS.to_string(), "--outdir"]).arg(tmp).arg(&lane.r1).arg(&lane.r2),
                )
            })
        }));
    }
    for lane in &lanes {
        let parts = ["fasterp".into(), fasterp_v.clone(), trim.to_string(), lane.fp1.clone(), lane.fp2.clone()];
        jobs.push(Box::new(move || {
            let rel = format!("qc/fasterp/{}", lane.title);
            engine_ref.step(&rel, &parts, |tmp| {
                let (json, html) = (tmp.join(format!("{}_fasterp_fastp.json", lane.title)), tmp.join(format!("{}_fasterp_fastp.html", lane.title)));
                let mut cmd = Command::new(&tools.fasterp);
                cmd.arg("-i").arg(&lane.r1).arg("-I").arg(&lane.r2);
                if trim {
                    cmd.arg("-o").arg(tmp.join(format!("trimmed_{}", lane.r1.file_name().unwrap().to_string_lossy())));
                    cmd.arg("-O").arg(tmp.join(format!("trimmed_{}", lane.r2.file_name().unwrap().to_string_lossy())));
                } else {
                    cmd.arg("-A");
                }
                cmd.args(["-G", "-Q", "-L", "--disable_trim_tail", "-w", &TOOL_THREADS.to_string(), "-R", &lane.title, "-j"]).arg(&json).arg("-h").arg(&html);
                engine_ref.tool(&rel, &mut cmd)?;
                make_fasterp_json_multiqc_compatible(&json, &lane.title)
            })
        }));
    }
    let lane_steps = parallel(jobs, (opts.index.threads / TOOL_THREADS).max(1))?;
    let (fastqc_steps, fasterp_steps) = lane_steps.split_at(lanes.len());

    // Salmon, one sample at a time with every thread.
    let mut salmon_steps = Vec::new();
    let mut cursor = 0;
    for (sample, sample_lanes) in per_sample {
        let mut parts =
            vec!["salmon".into(), salmon_v.clone(), opts.lib_type.clone(), reference.index_key.clone(), "--deterministic --seqBias --gcBias".to_string()];
        let (mut r1s, mut r2s) = (Vec::new(), Vec::new());
        for lane in sample_lanes {
            if trim {
                let done = &fasterp_steps[cursor];
                parts.push(done.hash.clone());
                r1s.push(done.dir.join(format!("trimmed_{}", lane.r1.file_name().unwrap().to_string_lossy())));
                r2s.push(done.dir.join(format!("trimmed_{}", lane.r2.file_name().unwrap().to_string_lossy())));
            } else {
                parts.push(format!("{}\0{}", lane.fp1, lane.fp2));
                r1s.push(lane.r1.clone());
                r2s.push(lane.r2.clone());
            }
            cursor += 1;
        }
        let rel = format!("salmon/{sample}");
        salmon_steps.push(engine.step_with_legacy_index(&rel, &parts, Some(reference), |tmp| {
            let index = if cx.stage == Stage::Quant { localized_index(&index_dir, &reference.index_key)? } else { index_dir.clone() };
            engine.tool(
                &rel,
                Command::new(salmon)
                    .args(["quant", "-i"])
                    .arg(&index)
                    .args(["-l", &opts.lib_type, "-1"])
                    .args(&r1s)
                    .arg("-2")
                    .args(&r2s)
                    .args(["-p", &opts.index.threads.to_string(), "--deterministic", "--seqBias", "--gcBias", "-o"])
                    .arg(tmp),
            )
        })?);
    }
    Ok(Quant { fastqc: fastqc_steps.to_vec(), fasterp: fasterp_steps.to_vec(), salmon: salmon_steps })
}

/// tximport, summaries, metrics, MultiQC and the provenance, from the finished per-sample steps.
fn finish(cx: Ctx, quant: Quant) -> Result<Vec<StepReport>> {
    let Ctx { opts, sheet, root, mut engine, versions, aggregate_versions, r_packages, reference, .. } = cx;
    // Verify-only applied to the per-sample steps; the cross-sample steps always run when stale.
    engine.verify = false;
    let (tools, salmon) = (&opts.tools, &opts.index.salmon);
    let Versions { salmon: salmon_v, fastqc: fastqc_v, fasterp: fasterp_v } = versions;
    let AggregateVersions { multiqc: multiqc_v, r: r_v } = aggregate_versions.expect("aggregate tools are probed for run and aggregate");
    let (fastqc_steps, fasterp_steps, salmon_steps) = (&quant.fastqc, &quant.fasterp, &quant.salmon);
    let gtf = reference.cache_dir.join("annotation.gtf.gz");

    let samplesheet = root.join("pipeline_info/samplesheet.normalized.csv");
    write_csv_file(&sheet.rows, &samplesheet, true)?;
    let sheet_sha = sha256_hex(fs::read(&samplesheet)?);
    let salmon_hashes: Vec<String> = salmon_steps.iter().map(|s| s.hash.clone()).collect();
    let quant_dirs: Vec<PathBuf> = salmon_steps.iter().map(|s| s.dir.clone()).collect();

    let scripts = root.join(".sns/scripts");
    fs::create_dir_all(&scripts)?;
    let (tximport_r, summary_r, multiqc_config) =
        (scripts.join("tximport_gene_summary.R"), scripts.join("estimated_count_summary.R"), scripts.join("multiqc_config.yml"));
    fs::write(&tximport_r, TXIMPORT_R)?;
    fs::write(&summary_r, SUMMARY_R)?;
    fs::write(&multiqc_config, MULTIQC_CONFIG)?;

    let mut parts = vec![
        "tximport".into(),
        r_v.clone(),
        format!("tximport {}", r_packages["tximport"]),
        format!("data.table {}", r_packages["data.table"]),
        sha256_hex(TXIMPORT_R),
        sheet_sha.clone(),
        reference.key.clone(),
    ];
    parts.extend(salmon_hashes.iter().cloned());
    let tximport = engine.step("tximport", &parts, |tmp| {
        engine.tool(
            "tximport",
            Command::new(&tools.rscript)
                .arg(&tximport_r)
                .arg("--quant_dirs")
                .args(&quant_dirs)
                .arg("--gtf")
                .arg(&gtf)
                .arg("--samplesheet")
                .arg(&samplesheet)
                .arg("--outdir")
                .arg(tmp),
        )
    })?;

    let parts =
        ["summary".into(), r_v.clone(), format!("data.table {}", r_packages["data.table"]), sha256_hex(SUMMARY_R), sheet_sha.clone(), tximport.hash.clone()];
    let summary = engine.step("summary", &parts, |tmp| {
        engine.tool(
            "summary",
            Command::new(&tools.rscript)
                .arg(&summary_r)
                .arg("--gene_estimated_counts")
                .arg(tximport.dir.join("salmon_gene_estimated_counts.tsv"))
                .arg("--samplesheet")
                .arg(&samplesheet)
                .arg("--outdir")
                .arg(tmp),
        )
    })?;

    let mut parts = vec!["metrics".into(), env!("CARGO_PKG_VERSION").to_string(), sheet_sha.clone(), summary.hash.clone()];
    parts.extend(salmon_hashes.iter().cloned());
    let metrics = engine.step("qc/metrics", &parts, |tmp| {
        export_metrics(
            &samplesheet,
            &quant_dirs,
            &summary.dir.join("sample_count_summary.tsv"),
            &tmp.join("salmon_metrics.tsv"),
            &tmp.join("pipeline_rna_qc_mqc.json"),
        )
    })?;

    let mut parts = vec!["multiqc".into(), multiqc_v.clone(), sha256_hex(MULTIQC_CONFIG), metrics.hash.clone()];
    parts.extend(fastqc_steps.iter().chain(fasterp_steps).chain(salmon_steps).map(|s| s.hash.clone()));
    engine.step("qc/multiqc", &parts, |tmp| {
        // Explicit report files and quant directories, so trimmed FASTQs are never scanned.
        let mut inputs = Vec::new();
        for step in fastqc_steps {
            inputs.extend(matching_files(&step.dir, "_fastqc.")?);
        }
        for step in fasterp_steps {
            inputs.extend(matching_files(&step.dir, "_fasterp_fastp.")?);
        }
        inputs.extend(quant_dirs.iter().cloned());
        inputs.push(metrics.dir.join("pipeline_rna_qc_mqc.json"));
        engine.tool(
            "qc/multiqc",
            Command::new(&tools.multiqc).args(&inputs).arg("--config").arg(&multiqc_config).arg("--outdir").arg(tmp).args([
                "--filename",
                "multiqc_report.html",
                "--force",
            ]),
        )
    })?;

    let mut reports = engine.reports.into_inner().unwrap();
    reports.sort_by(|a, b| a.step.cmp(&b.step));

    let found = |tool: &Path| resolve(tool).unwrap_or_else(|| tool.to_path_buf());
    let i = &opts.index;
    let input = match &opts.input {
        Input::Samplesheet(path) => serde_json::json!({ "kind": "samplesheet", "path": path }),
        Input::FastqDir(path, naming) => serde_json::json!({ "kind": "fastq_dir", "path": path, "naming": format!("{naming:?}") }),
    };
    provenance::write(
        &root,
        &Facts {
            command: &opts.command,
            parameters: serde_json::json!({
                "input": input, "outdir": root, "lib_type": opts.lib_type, "trim": opts.trim, "force": opts.force, "threads": i.threads,
                "salmon_k": i.salmon_k, "gencode_release": i.gencode_release, "genome_patch": i.genome_patch,
                "reference_dir": i.reference_dir, "cache_dir": i.cache_dir, "download": i.download,
            }),
            tools: vec![
                ("Salmon", found(salmon), salmon_v.clone()),
                ("FastQC", found(&tools.fastqc), fastqc_v.clone()),
                ("fasterp", found(&tools.fasterp), fasterp_v.clone()),
                ("MultiQC", found(&tools.multiqc), multiqc_v.clone()),
                ("Rscript", found(&tools.rscript), r_v.clone()),
            ],
            r_packages: &r_packages,
            reference: serde_json::from_slice(&fs::read(reference.cache_dir.join("reference_manifest.json"))?)?,
            cache_key: &reference.key,
            samplesheet_sha256: &sheet_sha,
            biological_samples: sheet.biological_samples(),
            fastq_pairs: sheet.fastq_pairs(),
            environment: environment(),
            steps: &reports,
        },
    )?;
    Ok(reports)
}

/// A node-local copy of the Salmon index when `$LOCALSCRATCH` is set, else the index itself.
/// Copied beside its final name and renamed, so a killed task never leaves a partial index behind;
/// the name carries the index key, so annotation-only cache entries share the copy.
fn localized_index(index: &Path, key: &str) -> Result<PathBuf> {
    let Some(scratch) = std::env::var_os("LOCALSCRATCH").filter(|s| !s.is_empty()).map(PathBuf::from) else {
        return Ok(index.to_path_buf());
    };
    let dest = scratch.join(format!("sns-index-{key}"));
    if !dest.is_dir() {
        fs::create_dir_all(&scratch)?;
        let tmp = tempfile::Builder::new().prefix(".sns-index.").tempdir_in(&scratch)?;
        copy_dir(index, tmp.path())?;
        // A task on the same node may have won the race; its copy is as good as ours.
        if let Err(e) = fs::rename(tmp.keep(), &dest) {
            ensure!(dest.is_dir(), "cannot copy the index to {}: {e}", dest.display());
        }
    }
    Ok(dest)
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir_all(&target)?;
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

pub fn run(opts: &RunOptions) -> Result<Vec<StepReport>> {
    let cx = start(opts, Stage::All, None)?;
    let quant = quant_steps(&cx)?;
    finish(cx, quant)
}

/// FastQC, fasterp and Salmon for one sample, against the index built by `sns index`.
pub fn quant(opts: &RunOptions, sample: &str) -> Result<Vec<StepReport>> {
    let cx = start(opts, Stage::Quant, Some(sample))?;
    quant_steps(&cx)?;
    let mut reports = cx.engine.reports.into_inner().unwrap();
    reports.sort_by(|a, b| a.step.cmp(&b.step));
    Ok(reports)
}

/// The cross-sample steps, once every sample's `sns quant` has finished with the same options.
pub fn aggregate(opts: &RunOptions) -> Result<Vec<StepReport>> {
    let cx = start(opts, Stage::Aggregate, None)?;
    let quant = quant_steps(&cx)?;
    let mut missing = std::mem::take(&mut *cx.engine.missing.lock().unwrap());
    if !missing.is_empty() {
        missing.sort();
        bail!(
            "cannot aggregate: {} per-sample step(s) have no done marker, or their inputs changed (FASTQs, --trim, --lib-type, \
             tool versions, reference):\n  {}\nrun `sns quant --sample <sample>` with the same options for each",
            missing.len(),
            missing.join("\n  ")
        );
    }
    finish(cx, quant)
}
