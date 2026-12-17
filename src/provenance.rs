//! `pipeline_info/run_provenance.json` and `software_versions.tsv`, written at the end of `sns run`.
//!
//! The record is rebuilt on every run, including one that skipped every step. The SHA-256 of each
//! final result file is recomputed from disk, so the record vouches for the files that exist, not
//! for what a marker claims.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde_json::{Value, json};

use crate::reference::sha256_file;
use crate::run::StepReport;

/// Directories whose files are all fingerprinted: the aggregated results.
const RESULT_DIRS: [&str; 3] = ["tximport", "summary", "qc/metrics"];
/// Per-sample Salmon results that are fingerprinted, relative to `salmon/<sample>/`.
const SAMPLE_FILES: [&str; 2] = ["quant.sf", "aux_info/meta_info.json"];

pub struct Facts<'a> {
    pub command: &'a [String],
    pub parameters: Value,
    /// `(name, resolved path, version output)`.
    pub tools: Vec<(&'static str, PathBuf, String)>,
    pub r_packages: &'a BTreeMap<String, String>,
    /// The reference cache manifest (inputs, Salmon version, k, hashes).
    pub reference: Value,
    pub cache_key: &'a str,
    pub samplesheet_sha256: &'a str,
    pub biological_samples: usize,
    pub fastq_pairs: usize,
    pub environment: Vec<String>,
    pub steps: &'a [StepReport],
}

/// `1970-01-01T00:00:00Z` for a Unix time in seconds (Hinnant's civil-from-days).
pub fn utc_iso(secs: u64) -> String {
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

fn collect(dir: &Path, root: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, root, out)?;
        } else if path.is_file() {
            out.insert(path.strip_prefix(root)?.to_string_lossy().into_owned(), sha256_file(&path)?);
        }
    }
    Ok(())
}

/// SHA-256 of every file in the result directories and of each sample's `quant.sf` and
/// `aux_info/meta_info.json`, keyed by path relative to `root`.
pub fn result_hashes(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut hashes = BTreeMap::new();
    for dir in RESULT_DIRS {
        if root.join(dir).is_dir() {
            collect(&root.join(dir), root, &mut hashes)?;
        }
    }
    if root.join("salmon").is_dir() {
        for sample in fs::read_dir(root.join("salmon"))? {
            let sample = sample?.path();
            for name in SAMPLE_FILES {
                let file = sample.join(name);
                if file.is_file() {
                    hashes.insert(file.strip_prefix(root)?.to_string_lossy().into_owned(), sha256_file(&file)?);
                }
            }
        }
    }
    Ok(hashes)
}

fn write_atomically(path: &Path, content: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn write(root: &Path, facts: &Facts) -> Result<()> {
    let dir = root.join("pipeline_info");
    fs::create_dir_all(&dir)?;
    let version = env!("CARGO_PKG_VERSION");
    let tools: serde_json::Map<String, Value> = facts.tools.iter().map(|(name, path, v)| (name.to_string(), json!({ "path": path, "version": v }))).collect();
    let steps: Vec<Value> = facts.steps.iter().map(|s| json!({ "step": s.step, "ran": s.ran })).collect();
    let record = json!({
        "sns_version": version,
        "completed_at": utc_iso(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs()),
        "command": facts.command,
        "working_directory": std::env::current_dir()?,
        "parameters": facts.parameters,
        "samplesheet_sha256": facts.samplesheet_sha256,
        "biological_samples": facts.biological_samples,
        "fastq_pairs": facts.fastq_pairs,
        "tools": tools,
        "r_packages": facts.r_packages,
        "reference_cache_key": facts.cache_key,
        "reference": facts.reference,
        "environment": facts.environment,
        "steps": steps,
        "output_sha256": result_hashes(root)?,
    });
    write_atomically(&dir.join("run_provenance.json"), (serde_json::to_string_pretty(&record)? + "\n").as_bytes())?;

    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let mut tsv = format!("software\tversion\tpath\nsns\t{version}\t{exe}\n");
    for (name, path, v) in &facts.tools {
        tsv += &format!("{name}\t{v}\t{}\n", path.display());
    }
    for (package, v) in facts.r_packages {
        tsv += &format!("R package {package}\t{v}\t\n");
    }
    write_atomically(&dir.join("software_versions.tsv"), tsv.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::utc_iso;

    #[test]
    fn iso_timestamps() {
        assert_eq!(utc_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_iso(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(utc_iso(4_102_444_799), "2099-12-31T23:59:59Z");
    }
}
