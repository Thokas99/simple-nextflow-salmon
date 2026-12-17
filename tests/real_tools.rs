//! End to end with the real tools on the simulated dataset in `tests/fixtures/sim`.
//!
//! Skipped unless `SNS_REAL_TOOLS` names a directory holding executables `salmon`, `fastqc`,
//! `fasterp`, `multiqc` and `Rscript` (with tximport and data.table). They may be wrappers, e.g.
//!
//!     exec apptainer exec sns.sif salmon "$@"
//!
//! Run with `SNS_REAL_TOOLS=/path/to/wrappers cargo test --test real_tools -- --nocapture`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::tempdir;

fn sns(tools: &Path, work: &Path, extra: &[&str]) -> Output {
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    Command::new(env!("CARGO_BIN_EXE_sns"))
        .current_dir(env!("CARGO_MANIFEST_DIR")) // the samplesheet's paths are relative to the repository
        .args(["run", "--samplesheet", "tests/fixtures/sim/samplesheet.csv", "--reference-dir", "tests/fixtures/sim/reference/raw", "--threads", "4"])
        .arg("--outdir")
        .arg(work.join("out"))
        .arg("--cache-dir")
        .arg(work.join("derived"))
        .args(extra)
        .env("PATH", path)
        .output()
        .unwrap()
}

fn num_reads(quant_dir: &Path) -> BTreeMap<String, f64> {
    let text = fs::read_to_string(quant_dir.join("quant.sf")).unwrap();
    text.lines()
        .skip(1)
        .filter(|l| l.starts_with("ENST"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].to_string(), f[4].parse().unwrap())
        })
        .collect()
}

/// Transcript IDs from least to most abundant in the simulation (weights 1:2:4:8:16:32).
fn expected_ranking() -> Vec<String> {
    (1..=6).map(|i| format!("ENST{i:06}.1")).collect()
}

fn ranking(counts: &BTreeMap<String, f64>) -> Vec<String> {
    let mut ids: Vec<&String> = counts.keys().collect();
    ids.sort_by(|a, b| counts[*a].partial_cmp(&counts[*b]).unwrap());
    ids.into_iter().cloned().collect()
}

#[test]
fn real_tools_follow_lane_order_abundance_and_resume() {
    let Some(tools) = std::env::var_os("SNS_REAL_TOOLS").map(PathBuf::from) else {
        eprintln!("skipped: set SNS_REAL_TOOLS to a directory of real salmon/fastqc/fasterp/multiqc/Rscript executables");
        return;
    };
    let work = tempdir().unwrap();
    let first = sns(&tools, work.path(), &[]);
    let stderr = String::from_utf8_lossy(&first.stderr);
    assert!(first.status.success(), "{stderr}");
    assert!(stderr.contains("12 step(s) ran, 0 skipped"), "{stderr}");

    // Lanes: the samplesheet lists S1's lane 2 first; Salmon must have been given lane 1 first.
    // Salmon records the command it ran in cmd_info.json.
    let out = work.path().join("out");
    let cmd: serde_json::Value = serde_json::from_slice(&fs::read(out.join("salmon/S1/cmd_info.json")).unwrap()).unwrap();
    let lanes = |key: &str| -> Vec<String> {
        cmd[key]
            .as_array()
            .unwrap_or_else(|| panic!("no {key} in cmd_info.json: {cmd}"))
            .iter()
            .map(|v| Path::new(v.as_str().unwrap()).file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(lanes("mates1"), ["S1_lane1_R1.fastq.gz", "S1_lane2_R1.fastq.gz"]);
    assert_eq!(lanes("mates2"), ["S1_lane1_R2.fastq.gz", "S1_lane2_R2.fastq.gz"]);

    // Abundance: the simulated ranking is recovered in both samples, and all reads are accounted for.
    for (sample, pairs) in [("S1", 1200.0), ("S2", 900.0)] {
        let counts = num_reads(&out.join("salmon").join(sample));
        assert_eq!(ranking(&counts), expected_ranking(), "{sample}: {counts:?}");
        let total: f64 = counts.values().sum();
        assert!((total - pairs).abs() <= 0.02 * pairs, "{sample}: {total} fragments for {pairs} simulated pairs");
    }
    // The gene-level matrix from tximport has the same ranking (one gene per transcript here).
    let matrix = fs::read_to_string(out.join("tximport/salmon_gene_estimated_counts.tsv")).unwrap();
    let header: Vec<&str> = matrix.lines().next().unwrap().split('\t').collect();
    let column = header.iter().position(|h| *h == "S2").unwrap();
    let genes: BTreeMap<String, f64> = matrix
        .lines()
        .skip(1)
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].replace("ENSG", "ENST"), f[column].parse().unwrap())
        })
        .collect();
    assert_eq!(ranking(&genes), expected_ranking(), "{genes:?}");

    // MultiQC saw every module.
    let data = fs::read_to_string(out.join("qc/multiqc/multiqc_data/multiqc_data.json")).unwrap();
    for module in ["multiqc_fastqc", "multiqc_fastp", "multiqc_salmon", "multiqc_general_stats"] {
        assert!(data.contains(module), "MultiQC did not report {module}");
    }

    // The provenance names the real tools and R packages and vouches for the result files.
    let record: serde_json::Value = serde_json::from_slice(&fs::read(out.join("pipeline_info/run_provenance.json")).unwrap()).unwrap();
    assert!(record["tools"]["Salmon"]["version"].as_str().unwrap().contains("salmon"), "{record}");
    for package in ["tximport", "data.table"] {
        assert!(record["r_packages"][package].as_str().is_some_and(|v| !v.is_empty()), "{package}: {record}");
    }
    assert!(record["output_sha256"]["tximport/salmon_gene_estimated_counts.tsv"].as_str().is_some_and(|h| h.len() == 64));
    assert!(out.join("pipeline_info/software_versions.tsv").is_file());

    // A rerun skips every step.
    let second = sns(&tools, work.path(), &[]);
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(second.status.success(), "{stderr}");
    assert!(stderr.contains("0 step(s) ran, 12 skipped"), "{stderr}");
}
