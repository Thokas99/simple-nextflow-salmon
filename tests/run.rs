//! `sns run` end to end with stub tools on PATH: resume, invalidation, lane order and failure recovery.

mod common;

use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use common::{gz, write_fastq};
use tempfile::{TempDir, tempdir};

const PRELUDE: &str = "#!/bin/sh\necho \"$(basename \"$0\") $*\" >> \"$SNS_STUB_LOG\"\n";

const SALMON: &str = r#"case "$1" in
--version) echo "salmon 2.13.0"; exit 0;;
index)
  shift; while [ $# -gt 0 ]; do case "$1" in -t) t=$2; shift;; -i) i=$2; shift;; -k) k=$2; shift;; esac; shift; done
  test -s "$t" || exit 1
  mkdir -p "$i"; for n in index.ctab index.ectab index.refinfo index.ssi refseq.bin refseq_offsets.json; do echo stub > "$i/$n"; done
  printf '{"salmon_version":"2.13.0","k":%s,"has_ec_table":true,"num_refs":1,"num_decoys":0}' "$k" > "$i/info.json";;
quant)
  if [ "${SNS_STUB_FAIL:-}" = salmon-quant ]; then echo "boom: stub salmon quant failure" >&2; exit 3; fi
  shift; while [ $# -gt 0 ]; do case "$1" in -o) o=$2; shift;; esac; shift; done
  mkdir -p "$o/aux_info"
  printf 'Name\tLength\tEffectiveLength\tTPM\tNumReads\nENST000001.1\t1000\t900\t5.0\t10.5\n' > "$o/quant.sf"
  printf '{"num_processed":800,"num_mapped":720,"percent_mapped":90.0,"detected_library_type":"ISR","frag_length_mean":250.0,"frag_length_sd":40.0,"salmon_version":"2.13.0"}' > "$o/aux_info/meta_info.json";;
esac
"#;

const FASTQC: &str = r#"[ "$1" = --version ] && { echo "FastQC-Rust rewrite v1.1.1"; exit 0; }
files=""
while [ $# -gt 0 ]; do case "$1" in --threads) shift 2;; --outdir) o=$2; shift 2;; *) files="$files $1"; shift;; esac; done
for f in $files; do b=$(basename "$f"); b=${b%.gz}; b=${b%.fastq}; b=${b%.fq}; echo html > "$o/${b}_fastqc.html"; echo zip > "$o/${b}_fastqc.zip"; done
"#;

// Lane 1 is slow, so with several threads lane 2 finishes first: the race the sorted order must survive.
const FASTERP: &str = r#"[ "$1" = --version ] && { echo "fasterp 0.4.0"; exit 0; }
while [ $# -gt 0 ]; do case "$1" in -i) i=$2; shift 2;; -I) I=$2; shift 2;; -o) o=$2; shift 2;; -O) O=$2; shift 2;; -j) j=$2; shift 2;; -h) h=$2; shift 2;; -R|-w) shift 2;; *) shift;; esac; done
case "$i" in *lane1*) sleep 1;; esac
printf '{"duplication":{"rate":0.1},"summary":{"before_filtering":{"total_reads":4},"after_filtering":{"total_reads":4}},"filtering_result":{}}' > "$j"
echo html > "$h"
if [ -n "${o:-}" ]; then cp "$i" "$o"; cp "$I" "$O"; fi
echo "fasterp-done $i" >> "$SNS_STUB_LOG"
"#;

const MULTIQC: &str = r#"[ "$1" = --version ] && { echo "multiqc, version 1.35"; exit 0; }
while [ $# -gt 0 ]; do case "$1" in --outdir) o=$2; shift 2;; --filename) f=$2; shift 2;; --config) shift 2;; *) shift;; esac; done
mkdir -p "$o/multiqc_data"; echo '<html>stub</html>' > "$o/$f"; echo '{}' > "$o/multiqc_data/multiqc_data.json"
"#;

const RSCRIPT: &str = r#"[ "$1" = --version ] && { echo "Rscript (R) version 4.5.3" >&2; exit 0; }
[ "$1" = -e ] && { printf 'tximport\t%s\ndata.table\t%s\n' "${SNS_STUB_TXIMPORT:-1.42.0}" "${SNS_STUB_DATATABLE:-1.18.6.1}"; exit 0; }
script=$1; shift; mode=""; dirs=""
while [ $# -gt 0 ]; do case "$1" in
  --quant_dirs) mode=dirs; shift;;
  --gtf) gtf=$2; mode=""; shift 2;;
  --samplesheet) sheet=$2; mode=""; shift 2;;
  --outdir) out=$2; mode=""; shift 2;;
  --gene_estimated_counts) counts=$2; mode=""; shift 2;;
  *) [ "$mode" = dirs ] && dirs="$dirs $1"; shift;; esac; done
samples=$(awk -F, 'NR>1 { gsub(/"/, "", $1); if (!seen[$1]++) printf "%s ", $1 }' "$sheet")
case "$script" in
*tximport_gene_summary.R)
  test -s "$gtf" || { echo "missing gtf $gtf" >&2; exit 1; }
  for d in $dirs; do test -s "$d/quant.sf" || { echo "missing quant.sf in $d" >&2; exit 1; }; done
  header="gene_id\tgene_name"; row="ENSG000001.1\tTEST1"
  for s in $samples; do header="$header\t$s"; row="$row\t10.5"; done
  printf "$header\n$row\n" > "$out/salmon_gene_estimated_counts.tsv"
  for f in salmon_gene_tpm.tsv salmon_gene_average_effective_length.tsv tx2gene.tsv gene_annotation.tsv sample_metadata.tsv tximport_summary.tsv; do cp "$out/salmon_gene_estimated_counts.tsv" "$out/$f"; done
  : > "$out/salmon_gene_tximport.rds";;
*estimated_count_summary.R)
  test -s "$counts" || { echo "missing counts" >&2; exit 1; }
  printf 'sample\ttotal_estimated_fragments\tgenes_with_estimated_count_gt_0\n' > "$out/sample_count_summary.tsv"
  for s in $samples; do printf '%s\t10.5\t1\n' "$s" >> "$out/sample_count_summary.tsv"; done
  cp "$out/sample_count_summary.tsv" "$out/gene_count_summary.tsv";;
esac
"#;

/// Stubs are written once per process, before any test thread can fork (a script still open for
/// writing makes a concurrent exec fail with ETXTBSY).
fn stub_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("run-stubs");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (name, body) in [("salmon", SALMON), ("fastqc", FASTQC), ("fasterp", FASTERP), ("multiqc", MULTIQC), ("Rscript", RSCRIPT)] {
            let path = dir.join(name);
            fs::write(&path, format!("{PRELUDE}{body}")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        dir
    })
}

struct World {
    _dir: TempDir,
    root: PathBuf,
}

impl World {
    /// Samples A (two lanes, listed lane 2 first) and B, plus a tiny GENCODE-shaped reference.
    fn new() -> Self {
        stub_dir();
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (raw, fq) = (root.join("raw"), root.join("fq"));
        fs::create_dir_all(&raw).unwrap();
        gz(&raw.join("gencode.v50.transcripts.fa.gz"), ">ENST000001.1 x\nACGT\n");
        gz(&raw.join("GRCh38.p14.genome.fa.gz"), ">chr1\nAAAA\n");
        gz(
            &raw.join("gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz"),
            "chr1\ttest\ttranscript\t1\t4\t.\t+\t.\tgene_id \"G\"; transcript_id \"ENST000001.1\";\n",
        );
        let mut sheet = String::from("sample,fastq_1,fastq_2\n");
        for (sample, stem) in [("A", "A_lane2"), ("A", "A_lane1"), ("B", "B")] {
            write_fastq(&fq.join(format!("{stem}_R1.fastq")), &format!("{stem}/1"));
            write_fastq(&fq.join(format!("{stem}_R2.fastq")), &format!("{stem}/2"));
            sheet += &format!("{sample},{0}/{stem}_R1.fastq,{0}/{stem}_R2.fastq\n", fq.display());
        }
        fs::write(root.join("samples.csv"), sheet).unwrap();
        Self { _dir: dir, root }
    }

    fn sns(&self, extra: &[&str], env: &[(&str, &str)]) -> Output {
        self.cmd("run", &[], extra, env)
    }

    /// `sns <subcommand> <lead> --samplesheet ... <extra>` with the stub tools first on PATH.
    fn cmd(&self, subcommand: &str, lead: &[&str], extra: &[&str], env: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sns"));
        cmd.arg(subcommand)
            .args(lead)
            .arg("--samplesheet")
            .arg(self.root.join("samples.csv"))
            .arg("--outdir")
            .arg(self.root.join("out"))
            .arg("--reference-dir")
            .arg(self.root.join("raw"))
            .arg("--cache-dir")
            .arg(self.root.join("derived"))
            .args(["--threads", "8"])
            .args(extra);
        self.exec(cmd, env)
    }

    fn exec(&self, mut cmd: Command, env: &[(&str, &str)]) -> Output {
        let path = format!("{}:{}", stub_dir().display(), std::env::var("PATH").unwrap());
        cmd.env("PATH", path).env("SNS_STUB_LOG", self.root.join("calls.log"));
        for (key, value) in env {
            cmd.env(key, value);
        }
        cmd.output().unwrap()
    }

    /// `sns index` against the test reference, as the index job of a Slurm run does.
    fn index(&self) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sns"));
        cmd.arg("index").arg("--reference-dir").arg(self.root.join("raw")).arg("--cache-dir").arg(self.root.join("derived"));
        self.exec(cmd, &[])
    }

    fn out(&self) -> PathBuf {
        self.root.join("out")
    }

    /// Tool invocations so far, without `--version` and R package probes.
    fn calls(&self) -> Vec<String> {
        let log = fs::read_to_string(self.root.join("calls.log")).unwrap_or_default();
        log.lines().filter(|l| !l.contains("--version") && !l.starts_with("Rscript -e ")).map(String::from).collect()
    }

    fn count(&self, prefix: &str) -> usize {
        self.calls().iter().filter(|c| c.starts_with(prefix)).count()
    }

    fn full_reference_key(&self) -> String {
        fs::read_dir(self.root.join("derived"))
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| entry.path().join("reference_manifest.json").is_file())
            .unwrap()
            .file_name()
            .into_string()
            .unwrap()
    }

    fn rewrite_salmon_marker_index(&self, sample: &str, key: &str, rehash: bool) {
        let path = self.out().join(".sns/steps").join(format!("salmon__{sample}.json"));
        let mut marker: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let step = marker["step"].as_str().unwrap().to_string();
        let mut inputs: Vec<String> = marker["inputs"].as_array().unwrap().iter().map(|value| value.as_str().unwrap().to_string()).collect();
        inputs[3] = key.to_string();
        marker["inputs"] = serde_json::json!(inputs);
        if rehash {
            marker["hash"] = serde_json::json!(step_hash(&step, &inputs));
        }
        fs::write(path, serde_json::to_vec_pretty(&marker).unwrap()).unwrap();
    }

    fn legacy_salmon_markers(&self) {
        let key = self.full_reference_key();
        for sample in ["A", "B"] {
            self.rewrite_salmon_marker_index(sample, &key, true);
        }
    }
}

/// `(finished, skipped)` step names from the CLI's progress events.
fn steps(output: &Output) -> (Vec<String>, Vec<String>) {
    let (mut finished, mut skipped) = (Vec::new(), Vec::new());
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        let Some((state, step)) = line.split_once(": ") else { continue };
        match state {
            "Finished" => finished.push(step.to_string()),
            "Skipped" => skipped.push(step.to_string()),
            _ => {}
        }
    }
    (finished, skipped)
}

fn event(output: &Output, state: &str, step: &str) -> usize {
    let expected = format!("{state}: {step}");
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .position(|line| line == expected.as_str())
        .unwrap_or_else(|| panic!("missing event '{expected}':\n{}", String::from_utf8_lossy(&output.stderr)))
}

fn ok(output: &Output) {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn names(list: &[&str]) -> Vec<String> {
    sorted(list.iter().map(|s| s.to_string()).collect())
}

fn step_hash(step: &str, inputs: &[String]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(format!("{step}\0{}", inputs.join("\0"))).iter().map(|b| format!("{b:02x}")).collect()
}

const AGGREGATES: [&str; 4] = ["qc/metrics", "qc/multiqc", "summary", "tximport"];

#[test]
fn runs_every_step_then_skips_everything_on_rerun() {
    let world = World::new();
    let first = world.sns(&[], &[]);
    ok(&first);
    assert!(first.stdout.is_empty(), "progress belongs on stderr");
    assert!(event(&first, "Running", "tximport") < event(&first, "Finished", "tximport"));
    let (ran, skipped) = steps(&first);
    assert_eq!((ran.len(), skipped.len()), (12, 0), "3 fastqc + 3 fasterp + 2 salmon + 4 aggregates");

    let out = world.out();
    for file in [
        "qc/multiqc/multiqc_report.html",
        "tximport/salmon_gene_estimated_counts.tsv",
        "summary/sample_count_summary.tsv",
        "qc/metrics/salmon_metrics.tsv",
        "qc/metrics/pipeline_rna_qc_mqc.json",
        "salmon/A/quant.sf",
        "salmon/B/quant.sf",
        "pipeline_info/samplesheet.normalized.csv",
    ] {
        assert!(out.join(file).is_file(), "missing {file}");
    }
    let metrics = fs::read_to_string(out.join("qc/metrics/salmon_metrics.tsv")).unwrap();
    assert!(metrics.contains("\nA\t800\t720\t90.0\tISR\t250.0\t40.0\t2.13.0\t2\n") && metrics.contains("\nB\t"), "{metrics}");
    assert_eq!(fs::read_dir(out.join(".sns/tmp")).unwrap().count(), 0, "no temporary directory is left behind");

    // The sheet lists lane 2 first; Salmon must still get lane 1 first, with the documented flags.
    let fq = world.root.join("fq");
    let quant_a = world.calls().into_iter().find(|c| c.starts_with("salmon quant") && c.contains("/tmp/salmon__A.")).unwrap();
    assert!(quant_a.contains(&format!("-1 {0}/A_lane1_R1.fastq {0}/A_lane2_R1.fastq -2 {0}/A_lane1_R2.fastq {0}/A_lane2_R2.fastq", fq.display())), "{quant_a}");
    assert!(quant_a.contains("-l A ") && quant_a.contains("--deterministic --seqBias --gcBias"), "{quant_a}");

    // fasterp's JSON is rewritten summary-first with a `command` field for MultiQC 1.35.
    let json: serde_json::Value = serde_json::from_slice(&fs::read(out.join("qc/fasterp/A_A_lane1_R1/A_A_lane1_R1_fasterp_fastp.json")).unwrap()).unwrap();
    let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
    assert_eq!(&keys[..3], ["summary", "command", "duplication"], "{keys:?}");
    assert_eq!(json["command"], "fasterp -R A_A_lane1_R1");

    let before = world.calls().len();
    let second = world.sns(&[], &[]);
    ok(&second);
    let (ran, skipped) = steps(&second);
    assert_eq!((ran.len(), skipped.len()), (0, 12));
    assert!(second.stdout.is_empty(), "progress belongs on stderr");
    let _ = event(&second, "Skipped", "salmon/A");
    assert_eq!(world.calls().len(), before, "a full skip must not run any tool");
}

#[test]
fn accepts_legacy_salmon_markers_for_an_exact_reference() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    world.legacy_salmon_markers();
    let before = world.calls();

    let output = world.sns(&[], &[]);
    ok(&output);
    let (ran, skipped) = steps(&output);
    assert_eq!(
        (sorted(ran), sorted(skipped)),
        (
            names(&AGGREGATES),
            names(&[
                "qc/fastqc/A_A_lane1_R1",
                "qc/fastqc/A_A_lane2_R1",
                "qc/fastqc/B_B_R1",
                "qc/fasterp/A_A_lane1_R1",
                "qc/fasterp/A_A_lane2_R1",
                "qc/fasterp/B_B_R1",
                "salmon/A",
                "salmon/B",
            ])
        )
    );
    let calls = world.calls();
    assert!(
        calls[before.len()..].iter().all(|call| !call.starts_with("salmon quant") && !call.starts_with("fastqc ") && !call.starts_with("fasterp ")),
        "legacy Salmon markers must not rerun per-sample steps"
    );
}

#[test]
fn rejects_legacy_markers_with_unrelated_index_or_invalid_input_hash() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    let legacy_key = world.full_reference_key();
    let b_marker_path = world.out().join(".sns/steps/salmon__B.json");
    let canonical_b_hash: serde_json::Value = serde_json::from_slice(&fs::read(&b_marker_path).unwrap()).unwrap();
    let canonical_b_hash = canonical_b_hash["hash"].as_str().unwrap().to_string();

    world.rewrite_salmon_marker_index("A", "unrelated-index", true);
    world.rewrite_salmon_marker_index("B", &legacy_key, false);
    let mut b_marker: serde_json::Value = serde_json::from_slice(&fs::read(&b_marker_path).unwrap()).unwrap();
    let b_inputs: Vec<String> = b_marker["inputs"].as_array().unwrap().iter().map(|value| value.as_str().unwrap().to_string()).collect();
    let forged_hash = "forged";
    assert_ne!(forged_hash, canonical_b_hash);
    assert_ne!(forged_hash, step_hash("salmon/B", &b_inputs));
    b_marker["hash"] = serde_json::json!(forged_hash);
    fs::write(&b_marker_path, serde_json::to_vec_pretty(&b_marker).unwrap()).unwrap();

    let output = world.sns(&[], &[]);
    ok(&output);
    let (ran, skipped) = steps(&output);
    assert_eq!(sorted(ran), names(&["salmon/A", "salmon/B"]));
    assert_eq!(
        sorted(skipped),
        names(&[
            "qc/fastqc/A_A_lane1_R1",
            "qc/fastqc/A_A_lane2_R1",
            "qc/fastqc/B_B_R1",
            "qc/fasterp/A_A_lane1_R1",
            "qc/fasterp/A_A_lane2_R1",
            "qc/fasterp/B_B_R1",
            "qc/metrics",
            "qc/multiqc",
            "summary",
            "tximport",
        ])
    );
}

#[test]
fn touching_one_fastq_reruns_only_what_depends_on_it() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    world.legacy_salmon_markers();
    let quant_before = world.count("salmon quant");
    let fastq = world.root.join("fq/B_R1.fastq");
    File::options().write(true).open(&fastq).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();

    let output = world.sns(&[], &[]);
    ok(&output);
    let (ran, skipped) = steps(&output);
    let mut expected_ran = vec!["qc/fastqc/B_B_R1", "qc/fasterp/B_B_R1", "salmon/B"];
    expected_ran.extend(AGGREGATES);
    assert_eq!(sorted(ran), names(&expected_ran));
    assert_eq!(sorted(skipped), names(&["qc/fastqc/A_A_lane1_R1", "qc/fastqc/A_A_lane2_R1", "qc/fasterp/A_A_lane1_R1", "qc/fasterp/A_A_lane2_R1", "salmon/A"]));
    assert_eq!(world.count("salmon quant") - quant_before, 1);
}

#[test]
fn changing_a_parameter_reruns_salmon_and_downstream_but_not_qc() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    world.legacy_salmon_markers();
    let output = world.sns(&["--lib-type", "ISR"], &[]);
    ok(&output);
    let (ran, skipped) = steps(&output);
    let mut expected = vec!["salmon/A", "salmon/B"];
    expected.extend(AGGREGATES);
    assert_eq!(sorted(ran), names(&expected));
    assert_eq!(skipped.len(), 6, "all FastQC and fasterp steps are unaffected by the library type");
}

#[test]
fn gtf_only_change_skips_salmon_and_reruns_aggregate() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    world.legacy_salmon_markers();
    let before = world.calls();
    let gtf = world.root.join("raw/gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz");
    gz(&gtf, "chr1\ttest\ttranscript\t1\t4\t.\t+\t.\tgene_id \"G2\"; transcript_id \"ENST000001.1\";\n");

    let output = world.sns(&[], &[]);
    ok(&output);

    let (ran, skipped) = steps(&output);
    assert_eq!(sorted(ran), names(&AGGREGATES));
    assert_eq!(skipped.len(), 8, "all QC and Salmon steps are unaffected by a GTF-only change");
    assert_eq!(world.calls().iter().filter(|c| c.starts_with("salmon quant")).count(), before.iter().filter(|c| c.starts_with("salmon quant")).count());
    assert_eq!(world.calls().iter().filter(|c| c.starts_with("salmon index")).count(), 1);
    assert_eq!(world.calls().iter().filter(|c| c.starts_with("Rscript ")).count(), before.iter().filter(|c| c.starts_with("Rscript ")).count() + 2);
}
#[test]
fn force_reruns_every_step() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    world.legacy_salmon_markers();
    let output = world.sns(&["--force"], &[]);
    ok(&output);
    assert_eq!(steps(&output).0.len(), 12);
}

#[test]
fn aggregate_verifies_legacy_salmon_markers_without_running_steps() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    world.legacy_salmon_markers();
    let before = world.calls();

    let output = world.cmd("aggregate", &[], &[], &[]);
    ok(&output);
    for step in [
        "qc/fastqc/A_A_lane1_R1",
        "qc/fastqc/A_A_lane2_R1",
        "qc/fastqc/B_B_R1",
        "qc/fasterp/A_A_lane1_R1",
        "qc/fasterp/A_A_lane2_R1",
        "qc/fasterp/B_B_R1",
        "salmon/A",
        "salmon/B",
    ] {
        assert!(event(&output, "Checking", step) < event(&output, "Verified", step));
    }
    let (ran, skipped) = steps(&output);
    assert_eq!((sorted(ran), sorted(skipped)), (names(&AGGREGATES), Vec::new()));
    let calls = world.calls();
    let aggregate_calls = &calls[before.len()..];
    assert!(
        aggregate_calls.iter().all(|call| !call.starts_with("salmon quant") && !call.starts_with("fastqc ") && !call.starts_with("fasterp ")),
        "aggregate must verify markers without executing per-sample steps"
    );
    assert_eq!(aggregate_calls.iter().filter(|call| call.starts_with("Rscript ")).count(), 2);
    assert_eq!(aggregate_calls.iter().filter(|call| call.starts_with("multiqc ")).count(), 1);
}

#[test]
fn trimmed_reads_reach_salmon_in_lane_order_whatever_finishes_first() {
    let world = World::new();
    let output = world.sns(&["--trim"], &[]);
    ok(&output);
    let calls = world.calls();
    // The slow lane 1 must have finished after lane 2, or this test proves nothing.
    let done = |lane: &str| calls.iter().position(|c| c.starts_with("fasterp-done") && c.contains(lane)).unwrap();
    assert!(done("A_lane2_R1") < done("A_lane1_R1"), "stub race did not happen: {calls:?}");

    let quant_a = calls.iter().find(|c| c.starts_with("salmon quant") && c.contains("trimmed_A_lane1_R1")).unwrap();
    let (first, second) = (quant_a.find("trimmed_A_lane1_R1").unwrap(), quant_a.find("trimmed_A_lane2_R1").unwrap());
    assert!(first < second, "{quant_a}");
    assert!(world.out().join("qc/fasterp/A_A_lane1_R1/trimmed_A_lane1_R1.fastq").is_file());
    let multiqc = calls.iter().find(|c| c.starts_with("multiqc ")).unwrap();
    assert!(!multiqc.contains("trimmed_"), "MultiQC must not scan trimmed FASTQs: {multiqc}");
    assert!(multiqc.contains("_fasterp_fastp.json") && multiqc.contains("_fastqc.zip") && multiqc.contains("salmon/A"), "{multiqc}");
}

#[test]
fn a_failed_marker_publication_emits_failed_once() {
    let world = World::new();
    ok(&world.index());
    fs::create_dir_all(world.out().join(".sns")).unwrap();
    fs::write(world.out().join(".sns/steps"), "blocks marker publication").unwrap();

    let failed = world.cmd("quant", &["--sample", "B"], &[], &[]);
    assert!(!failed.status.success());
    let stderr = String::from_utf8_lossy(&failed.stderr);
    let steps = ["qc/fastqc/B_B_R1", "qc/fasterp/B_B_R1"];
    assert!(steps.iter().any(|step| stderr.contains(&format!("step '{step}' failed"))), "{stderr}");
    for step in steps {
        assert!(event(&failed, "Running", step) < event(&failed, "Failed", step));
        let failed_event = format!("Failed: {step}");
        assert_eq!(stderr.lines().filter(|line| *line == failed_event.as_str()).count(), 1, "{stderr}");
    }
}

#[test]
fn a_failed_step_leaves_nothing_behind_and_the_next_run_resumes_there() {
    let world = World::new();
    let failed = world.sns(&[], &[("SNS_STUB_FAIL", "salmon-quant")]);
    assert!(!failed.status.success());
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(stderr.contains("step 'salmon/A' failed") && stderr.contains("boom: stub salmon quant failure"), "{stderr}");
    assert!(event(&failed, "Running", "salmon/A") < event(&failed, "Failed", "salmon/A"));
    assert_eq!(stderr.lines().filter(|line| *line == "Failed: salmon/A").count(), 1, "{stderr}");
    let out = world.out();
    assert!(!out.join("salmon/A").exists() && !out.join(".sns/steps/salmon__A.json").exists());
    assert_eq!(fs::read_dir(out.join(".sns/tmp")).unwrap().count(), 0);
    assert!(out.join(".sns/steps/qc__fastqc__B_B_R1.json").is_file(), "completed steps keep their markers");

    let resumed = world.sns(&[], &[]);
    ok(&resumed);
    let (ran, skipped) = steps(&resumed);
    let mut expected = vec!["salmon/A", "salmon/B"];
    expected.extend(AGGREGATES);
    assert_eq!(sorted(ran), names(&expected));
    assert_eq!(skipped.len(), 6, "the six QC steps finished before the failure");
}

#[test]
fn fastq_dir_input_and_bad_arguments() {
    let world = World::new();
    let path = format!("{}:{}", stub_dir().display(), std::env::var("PATH").unwrap());
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sns"))
            .arg("run")
            .args(extra)
            .arg("--outdir")
            .arg(world.root.join("out2"))
            .arg("--reference-dir")
            .arg(world.root.join("raw"))
            .arg("--cache-dir")
            .arg(world.root.join("derived"))
            .env("PATH", &path)
            .env("SNS_STUB_LOG", world.root.join("calls.log"))
            .output()
            .unwrap()
    };
    let fq = world.root.join("fq");
    let output = run(&["--fastq-dir", fq.to_str().unwrap()]);
    ok(&output);
    assert!(world.root.join("out2/salmon/B/quant.sf").is_file());
    assert!(!run(&["--fastq-dir", fq.to_str().unwrap(), "--samplesheet", "x.csv"]).status.success());
    let bad = run(&["--fastq-dir", fq.to_str().unwrap(), "--lib-type", "XYZ"]);
    assert!(String::from_utf8_lossy(&bad.stderr).contains("--lib-type 'XYZ' is invalid"));
}

#[test]
fn r_package_versions_are_part_of_the_step_hashes() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    let all_after_tximport = ["qc/metrics", "qc/multiqc", "summary", "tximport"];

    // data.table is used by both R steps; everything downstream of them reruns, nothing upstream does.
    let output = world.sns(&[], &[("SNS_STUB_DATATABLE", "1.19.0")]);
    ok(&output);
    let (ran, skipped) = steps(&output);
    assert_eq!(sorted(ran), names(&all_after_tximport));
    assert_eq!(skipped.len(), 8);

    // tximport itself is used only by the tximport step, and the summary depends on that step's hash.
    let output = world.sns(&[], &[("SNS_STUB_DATATABLE", "1.19.0"), ("SNS_STUB_TXIMPORT", "1.43.0")]);
    ok(&output);
    assert_eq!(sorted(steps(&output).0), names(&all_after_tximport));
    let output = world.sns(&[], &[("SNS_STUB_DATATABLE", "1.19.0"), ("SNS_STUB_TXIMPORT", "1.43.0")]);
    assert_eq!(steps(&output).0.len(), 0, "unchanged versions skip everything");
}

#[test]
fn a_missing_r_package_stops_the_run_before_any_step() {
    let world = World::new();
    let dir = tempdir().unwrap();
    let rscript = dir.path().join("Rscript");
    fs::write(
        &rscript,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'Rscript (R) version 4.5.3' >&2;; -e) printf 'tximport\\tMISSING\\ndata.table\\t1.18.6.1\\n';; esac\n",
    )
    .unwrap();
    fs::set_permissions(&rscript, fs::Permissions::from_mode(0o755)).unwrap();
    let output = world.sns(&["--rscript", rscript.to_str().unwrap()], &[]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not installed") && String::from_utf8_lossy(&output.stderr).contains("tximport"));
    assert_eq!(world.count("fastqc"), 0, "nothing may run before the environment is checked");
}

fn sha(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(fs::read(path).unwrap()).iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn run_reuses_its_salmon_version_probe_for_reference_identity() {
    let world = World::new();
    ok(&world.sns(&[], &[]));

    let calls_file = world.root.join("calls.log");
    let count_probes = || fs::read_to_string(&calls_file).unwrap().lines().filter(|line| *line == "salmon --version").count();
    assert_eq!(count_probes(), 1);

    let key = world.full_reference_key();
    let cache = world.root.join("derived").join(&key);
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(cache.join("reference_manifest.json")).unwrap()).unwrap();
    let info: serde_json::Value = serde_json::from_slice(&fs::read(cache.join("salmon_index/info.json")).unwrap()).unwrap();
    assert_eq!(manifest["salmon_version"], "2.13.0");
    assert_eq!(info["salmon_version"], manifest["salmon_version"]);

    ok(&world.cmd("quant", &["--sample", "A"], &[], &[]));
    assert_eq!(count_probes(), 2);
    ok(&world.cmd("aggregate", &[], &[], &[]));
    assert_eq!(count_probes(), 3);
}

#[test]
fn provenance_records_the_run_and_vouches_for_the_result_files() {
    let world = World::new();
    ok(&world.sns(&["--lib-type", "ISR"], &[("PIXI_ENVIRONMENT_NAME", "default")]));
    let info = world.out().join("pipeline_info");
    let record: serde_json::Value = serde_json::from_slice(&fs::read(info.join("run_provenance.json")).unwrap()).unwrap();

    assert_eq!(record["sns_version"], env!("CARGO_PKG_VERSION"));
    assert!(record["completed_at"].as_str().unwrap().ends_with('Z'));
    let command: Vec<&str> = record["command"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert!(command.contains(&"run") && command.contains(&"--lib-type") && command.contains(&"ISR"), "{command:?}");
    assert_eq!(record["parameters"]["lib_type"], "ISR");
    assert_eq!((record["parameters"]["trim"].as_bool(), record["parameters"]["salmon_k"].as_u64()), (Some(false), Some(31)));
    assert_eq!(record["parameters"]["input"]["kind"], "samplesheet");
    assert_eq!((record["biological_samples"].as_u64(), record["fastq_pairs"].as_u64()), (Some(2), Some(3)));
    assert_eq!(record["samplesheet_sha256"], sha(&info.join("samplesheet.normalized.csv")));

    assert_eq!(record["tools"]["Salmon"]["version"], "salmon 2.13.0");
    assert_eq!(record["tools"]["Rscript"]["version"], "Rscript (R) version 4.5.3");
    assert!(record["tools"]["MultiQC"]["path"].as_str().unwrap().ends_with("run-stubs/multiqc"));
    assert_eq!((record["r_packages"]["tximport"].as_str(), record["r_packages"]["data.table"].as_str()), (Some("1.42.0"), Some("1.18.6.1")));
    assert_eq!(record["environment"], serde_json::json!(["pixi: default"]));

    // The reference: the cache key names the cache directory, and the manifest carries the input hashes.
    let key = record["reference_cache_key"].as_str().unwrap();
    assert!(world.root.join("derived").join(key).is_dir());
    assert_eq!(record["reference"]["salmon_version"], "2.13.0");
    for field in ["transcript_sha256", "genome_sha256", "gtf_sha256", "gentrome_sha256"] {
        let hash = record["reference"][field].as_str().unwrap();
        assert!(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()), "{field}: {hash}");
    }
    assert_eq!(record["steps"].as_array().unwrap().len(), 12);

    // Every file of tximport/, summary/ and qc/metrics/, and each sample's quant.sf and meta_info.json,
    // is listed with its real SHA-256, and nothing else.
    let listed: Vec<&String> = record["output_sha256"].as_object().unwrap().keys().collect();
    let mut on_disk = Vec::new();
    for dir in ["tximport", "summary", "qc/metrics"] {
        for entry in fs::read_dir(world.out().join(dir)).unwrap() {
            on_disk.push(format!("{dir}/{}", entry.unwrap().file_name().to_string_lossy()));
        }
    }
    for sample in ["A", "B"] {
        on_disk.push(format!("salmon/{sample}/quant.sf"));
        on_disk.push(format!("salmon/{sample}/aux_info/meta_info.json"));
    }
    on_disk.sort();
    assert_eq!(listed, on_disk.iter().collect::<Vec<_>>());
    for (file, hash) in record["output_sha256"].as_object().unwrap() {
        assert_eq!(hash.as_str().unwrap(), sha(&world.out().join(file)), "{file}");
    }
    assert!(!listed.iter().any(|f| f.starts_with("qc/fast") || f.starts_with("qc/fasterp") || f.starts_with("qc/multiqc")));

    let tsv = fs::read_to_string(info.join("software_versions.tsv")).unwrap();
    let rows: Vec<&str> = tsv.lines().collect();
    assert_eq!(rows[0], "software\tversion\tpath");
    assert!(rows.iter().any(|r| r.starts_with("Salmon\tsalmon 2.13.0\t")) && rows.iter().any(|r| r.starts_with("R package tximport\t1.42.0\t")), "{tsv}");

    // A run that skips everything still rewrites the record, with the same result hashes.
    let second = world.sns(&["--lib-type", "ISR"], &[]);
    assert_eq!(steps(&second).0.len(), 0);
    let again: serde_json::Value = serde_json::from_slice(&fs::read(info.join("run_provenance.json")).unwrap()).unwrap();
    assert_eq!(again["output_sha256"], record["output_sha256"]);
    assert!(again["steps"].as_array().unwrap().iter().all(|s| s["ran"] == false));
}

#[test]
fn a_modified_result_file_shows_up_in_the_next_provenance() {
    let world = World::new();
    ok(&world.sns(&[], &[]));
    let read = || -> serde_json::Value { serde_json::from_slice(&fs::read(world.out().join("pipeline_info/run_provenance.json")).unwrap()).unwrap() };
    let before = read();
    fs::write(world.out().join("summary/sample_count_summary.tsv"), "tampered\n").unwrap();
    ok(&world.sns(&[], &[]));
    let after = read();
    assert_ne!(after["output_sha256"]["summary/sample_count_summary.tsv"], before["output_sha256"]["summary/sample_count_summary.tsv"]);
    assert_eq!(after["output_sha256"]["tximport/salmon_gene_tpm.tsv"], before["output_sha256"]["tximport/salmon_gene_tpm.tsv"]);

    // Per-sample Salmon results are vouched for too.
    fs::write(world.out().join("salmon/A/quant.sf"), "Name\tLength\tEffectiveLength\tTPM\tNumReads\nENST000001.1\t1\t1\t1\t99\n").unwrap();
    ok(&world.sns(&[], &[]));
    let last = read();
    assert_ne!(last["output_sha256"]["salmon/A/quant.sf"], after["output_sha256"]["salmon/A/quant.sf"]);
    assert_eq!(last["output_sha256"]["salmon/B/quant.sf"], after["output_sha256"]["salmon/B/quant.sf"]);
}

#[test]
fn doctor_reports_versions_and_fails_when_a_tool_is_missing() {
    let world = World::new();
    let path = format!("{}:{}", stub_dir().display(), std::env::var("PATH").unwrap());
    let doctor = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sns")).arg("doctor").args(extra).env("PATH", &path).env("SNS_STUB_LOG", world.root.join("calls.log")).output().unwrap()
    };

    let output = doctor(&[]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}{}", String::from_utf8_lossy(&output.stderr));
    for expected in [
        "salmon 2.13.0",
        "FastQC-Rust rewrite v1.1.1",
        "fasterp 0.4.0",
        "multiqc, version 1.35",
        "Rscript (R) version 4.5.3",
        "R tximport",
        "1.42.0",
        "R data.table",
        "1.18.6.1",
        "cores",
        "memory",
        "open files",
        "environment",
    ] {
        assert!(text.contains(expected), "doctor output lacks {expected:?}:\n{text}");
    }
    assert!(text.contains(&format!("[{}/salmon]", stub_dir().display())), "the resolved path is shown:\n{text}");

    let output = doctor(&["--fasterp", "/nonexistent/fasterp"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("MISSING  fasterp"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("missing: fasterp"));

    // A missing R package counts as a missing tool.
    let output = doctor(&["--rscript", "/nonexistent/Rscript"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Rscript") && stderr.contains("R package tximport") && stderr.contains("R package data.table"), "{stderr}");
}

fn fails_naming(output: &Output, needles: &[&str]) {
    assert!(!output.status.success(), "expected a failure");
    let stderr = String::from_utf8_lossy(&output.stderr);
    for needle in needles {
        assert!(stderr.contains(needle), "stderr lacks '{needle}':\n{stderr}");
    }
}

#[test]
fn quant_does_not_require_aggregate_only_tools() {
    let w = World::new();
    let indexed = w.index();
    ok(&indexed);

    let output = w.cmd(
        "quant",
        &["--sample", "A"],
        &["--fastqc", "fastqc", "--fasterp", "fasterp", "--multiqc", "missing-multiqc", "--rscript", "missing-rscript"],
        &[],
    );
    ok(&output);

    let run = w.cmd("run", &[], &["--fastqc", "fastqc", "--fasterp", "fasterp", "--multiqc", "missing-multiqc", "--rscript", "missing-rscript"], &[]);
    fails_naming(&run, &["missing-multiqc"]);
}

#[test]
fn quant_per_sample_then_aggregate_matches_run_and_run_skips_everything() {
    let world = World::new();
    ok(&world.index());
    let scratch = world.root.join("scratch");
    let scratch_arg = scratch.to_str().unwrap();
    // $LOCALSCRATCH is not part of any hash, so a later `run` without it must skip.
    for sample in ["A", "B"] {
        ok(&world.cmd("quant", &["--sample", sample], &[], &[("LOCALSCRATCH", scratch_arg)]));
    }
    let quant_calls = world.calls();
    assert_eq!(quant_calls.iter().filter(|c| c.starts_with("salmon quant")).count(), 2);
    assert!(quant_calls.iter().any(|c| c.starts_with("salmon quant") && c.contains(&format!("-i {scratch_arg}/sns-index-"))), "{quant_calls:?}");
    assert!(world.out().join("salmon/A/quant.sf").is_file() && world.out().join("salmon/B/quant.sf").is_file());
    assert!(!world.out().join("tximport").exists(), "quant must not aggregate");

    let before = world.calls().len();
    ok(&world.cmd("aggregate", &[], &[], &[]));
    let aggregate_calls = world.calls()[before..].to_vec();
    assert!(
        aggregate_calls.iter().all(|c| !c.starts_with("salmon") && !c.starts_with("fastqc") && !c.starts_with("fasterp")),
        "aggregate reran a per-sample step: {aggregate_calls:?}"
    );
    assert!(world.out().join("qc/multiqc/multiqc_report.html").is_file());

    let before = world.calls().len();
    let output = world.sns(&[], &[]);
    ok(&output);
    assert_eq!(world.calls().len(), before, "run after quant + aggregate must skip every step");
    assert!(String::from_utf8_lossy(&output.stderr).contains("0 step(s) ran"), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn aggregate_still_requires_aggregate_only_tools() {
    let w = World::new();
    ok(&w.index());
    let output = w.cmd("aggregate", &[], &["--fastqc", "fastqc", "--fasterp", "fasterp", "--multiqc", "missing-multiqc", "--rscript", "missing-rscript"], &[]);
    fails_naming(&output, &["missing-multiqc"]);
}

#[test]
fn aggregate_names_the_sample_without_a_quant_and_runs_nothing() {
    let world = World::new();
    ok(&world.index());
    ok(&world.cmd("quant", &["--sample", "A"], &[], &[]));
    let before = world.calls().len();
    let missing = world.cmd("aggregate", &[], &[], &[]);
    fails_naming(&missing, &["salmon/B", "sns quant"]);
    assert!(event(&missing, "Checking", "salmon/B") < event(&missing, "Missing", "salmon/B"));
    assert_eq!(world.calls().len(), before, "a failed aggregate must not run a tool");
    // A changed option is reported the same way, not as a stale result.
    ok(&world.cmd("quant", &["--sample", "B"], &[], &[]));
    fails_naming(&world.cmd("aggregate", &[], &["--lib-type", "ISR"], &[]), &["salmon/A", "salmon/B"]);
    assert!(!world.out().join("tximport").exists());
}

#[test]
fn quant_never_builds_the_index_and_rejects_unknown_samples() {
    let world = World::new();
    fails_naming(&world.cmd("quant", &["--sample", "A"], &[], &[]), &["sns index"]);
    assert_eq!(world.count("salmon index"), 0, "quant must not build the index");
    ok(&world.index());
    fails_naming(&world.cmd("quant", &["--sample", "Z"], &[], &[]), &["'Z'", "A, B"]);
}

#[test]
fn generated_slurm_scripts_run_the_pipeline_and_submit_in_dependency_order() {
    let world = World::new();
    let bin = world.root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sns"), bin.join("sns")).unwrap();
    // The directory name needs quoting everywhere it is used.
    let slurm = world.root.join("sl urm's");
    let output = world.cmd("slurm", &[], &["--slurm-dir", slurm.to_str().unwrap(), "--partition", "batch"], &[]);
    ok(&output);
    let submit = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim());
    let generation = submit.parent().unwrap().to_path_buf();
    assert!(generation.starts_with(slurm.join("generations")));
    assert_eq!(fs::read_to_string(generation.join("samples.txt")).unwrap(), "A\nB\n");
    let full_sheet = fs::read_to_string(generation.join("samplesheet.csv")).unwrap();
    assert!(full_sheet.contains(&format!("\"{}/fq/", world.root.display())), "{full_sheet}");
    let sample_a = fs::read_to_string(generation.join("samples/A.csv")).unwrap();
    assert_eq!(sample_a.lines().count(), 3, "{sample_a}");
    assert!(sample_a.lines().skip(1).all(|row| row.starts_with("\"A\",")), "{sample_a}");
    assert!(generation.join("samples/B.csv").is_file());
    let quant_script = fs::read_to_string(generation.join("quant.sbatch")).unwrap();
    assert!(quant_script.contains("#SBATCH --array=1-2") && quant_script.contains("#SBATCH --partition=batch"), "{quant_script}");
    let old_sheet = world.root.join("samples.csv");
    let later_r1 = world.root.join("later/B_R1.fastq");
    let later_r2 = world.root.join("later/B_R2.fastq");
    write_fastq(&later_r1, "B/1");
    write_fastq(&later_r2, "B/2");
    fs::write(&old_sheet, format!("sample,fastq_1,fastq_2\nB,{},{}\n", later_r1.display(), later_r2.display())).unwrap();

    // submit.sh with a stub sbatch: ids are chained index -> array -> aggregate.
    let stub_sbatch = world.root.join("sbatch-bin");
    fs::create_dir_all(&stub_sbatch).unwrap();
    let script = format!("#!/bin/sh\necho \"$*\" >> '{0}/sbatch.log'\nn=$(wc -l < '{0}/sbatch.log')\necho \"$((100 + n));cluster\"\n", world.root.display());
    fs::write(stub_sbatch.join("sbatch"), script).unwrap();
    fs::set_permissions(stub_sbatch.join("sbatch"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}:{}:{}", stub_sbatch.display(), bin.display(), stub_dir().display(), std::env::var("PATH").unwrap());
    let submitted = world.exec(Command::new(&submit), &[("PATH", &path)]);
    ok(&submitted);
    let log = fs::read_to_string(world.root.join("sbatch.log")).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 3, "{log}");
    assert!(lines[0].ends_with("index.sbatch") && !lines[0].contains("--dependency"), "{log}");
    assert!(lines[1].contains("--dependency=afterok:101") && lines[1].ends_with("quant.sbatch"), "{log}");
    assert!(lines[2].contains("--dependency=afterok:102") && lines[2].ends_with("aggregate.sbatch"), "{log}");

    // The scripts themselves, as a Slurm node would run them.
    let run_script = |name: &str, task: Option<&str>| {
        let mut cmd = Command::new("bash");
        cmd.arg(generation.join(name)).env("SLURM_CPUS_PER_TASK", "4");
        if let Some(task) = task {
            cmd.env("SLURM_ARRAY_TASK_ID", task);
        }
        ok(&world.exec(cmd, &[("PATH", &path)]));
    };
    run_script("index.sbatch", None);
    run_script("quant.sbatch", Some("1"));
    run_script("quant.sbatch", Some("2"));
    run_script("aggregate.sbatch", None);
    assert!(world.out().join("salmon/A/quant.sf").is_file(), "old generation still quantifies A after source changes");

    let new_output = world.cmd("slurm", &[], &["--slurm-dir", slurm.to_str().unwrap(), "--partition", "batch"], &[]);
    ok(&new_output);
    let new_submit = PathBuf::from(String::from_utf8(new_output.stdout).unwrap().trim());
    assert_ne!(new_submit, submit, "each invocation needs its own snapshot");
    let new_generation = new_submit.parent().unwrap();
    assert_eq!(fs::read_to_string(new_generation.join("samples.txt")).unwrap(), "B\n");
    assert_eq!(fs::read_to_string(generation.join("samples.txt")).unwrap(), "A\nB\n");
    assert_eq!(fs::read_to_string(generation.join("samplesheet.csv")).unwrap(), full_sheet);
}
