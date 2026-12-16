#!/usr/bin/env bash
set -Eeuo pipefail

repo_dir=$(cd "$(dirname "$0")/.." && pwd)
tmp_dir=$(mktemp -d)
trap 'rm -rf "$tmp_dir"' EXIT
cd "$repo_dir"
profile=${SNS_TEST_PROFILE:-ci}
image=${SNS_TEST_IMAGE:-ghcr.io/thokas99/simple-nextflow-salmon:$(<VERSION)}
python3 tests/create_real_fixture.py "$tmp_dir"
mkdir -p "$tmp_dir/cache/legacy-cache"
printf 'legacy cache\n' >"$tmp_dir/cache/legacy-cache/marker"

run_real() {
  local name=$1 trim=$2
  local -a trim_args=()
  if [ "$trim" != "default" ]; then trim_args=(--trim "$trim"); fi
  nextflow run . -profile "$profile" --container_image "$image" "${trim_args[@]}" --samplesheet "$tmp_dir/samplesheet.csv" \
    --reference_dir "$tmp_dir/reference/raw" --reference_cache_dir "$tmp_dir/cache" \
    --outdir "$tmp_dir/results-$name" -work-dir "$tmp_dir/work-$name" >"$tmp_dir/$name.log" 2>&1 \
    || { cat "$tmp_dir/$name.log" >&2; return 1; }
  if [[ ",$profile," =~ ,(apptainer|docker|singularity), ]]; then
    awk -F '\t' -v image="$image" 'NR > 1 { seen=1; if ($4 != image || $6 != "COMPLETED") { print > "/dev/stderr"; bad=1 } }
      END { exit (!seen || bad) }' "$tmp_dir/results-$name/pipeline_info/execution_trace.tsv"
  fi
}

run_real default default
trace="$tmp_dir/results-default/pipeline_info/execution_trace.tsv"
test "$(awk -F '\t' '$3 == "SALMON_QUANT" {n++} END {print n+0}' "$trace")" -eq 1
test "$(awk -F '\t' '$3 == "FASTQC" {n++} END {print n+0}' "$trace")" -eq 2
test "$(awk -F '\t' '$3 == "FASTERP" {n++} END {print n+0}' "$trace")" -eq 2
test "$(awk -F '\t' '$3 == "SEQKIT_STATS" {n++} END {print n+0}' "$trace")" -eq 2
test -s "$tmp_dir/results-default/salmon/Synthetic/quant.sf"
awk -F '\t' 'NR > 1 && $5 > 0 {mapped=1} END {exit !mapped}' "$tmp_dir/results-default/salmon/Synthetic/quant.sf"
awk -F '\t' 'NR > 1 && $4 > 0 {valid=1} END {exit !valid}' "$tmp_dir/results-default/qc/salmon_metrics.tsv"
test "$(awk -F '\t' '$1 == "Synthetic" {print $9}' "$tmp_dir/results-default/qc/salmon_metrics.tsv")" -eq 2
test -s "$tmp_dir/results-default/pipeline_info/resolved_samplesheet.csv"
test -s "$tmp_dir/results-default/tximport/salmon_gene_estimated_counts.tsv"
test -s "$tmp_dir/results-default/tximport/salmon_gene_tximport.rds"
test -s "$tmp_dir/results-default/pipeline_info/run_provenance.json"
test -s "$tmp_dir/results-default/pipeline_info/software_versions.tsv"
awk -F '\t' '$1 == "Salmon" && $2 == "2.13.0" { found = 1 } END { exit !found }' "$tmp_dir/results-default/pipeline_info/software_versions.tsv"
awk -F '\t' '$1 == "FastQC-Rust" && $2 == "1.1.1" { found = 1 } END { exit !found }' "$tmp_dir/results-default/pipeline_info/software_versions.tsv"
grep -q '"state": "completed"' "$tmp_dir/results-default/pipeline_info/run_provenance.json"
grep -q '"fastq_pairs": 2' "$tmp_dir/results-default/pipeline_info/run_provenance.json"
test -s "$tmp_dir/results-default/qc/multiqc/multiqc_report.html"
grep -q '% Mapped' "$tmp_dir/results-default/qc/multiqc/multiqc_report.html"
grep -q 'Estimated library' "$tmp_dir/results-default/qc/multiqc/multiqc_report.html"
grep -q 'Detected genes' "$tmp_dir/results-default/qc/multiqc/multiqc_report.html"
grep -q 'fastqc' "$tmp_dir/results-default/qc/multiqc/multiqc_data/multiqc_data.json"
grep -q 'salmon' "$tmp_dir/results-default/qc/multiqc/multiqc_data/multiqc_data.json"
grep -q 'fastp' "$tmp_dir/results-default/qc/multiqc/multiqc_data/multiqc_data.json"
grep -q 'seqkit' "$tmp_dir/results-default/qc/multiqc/multiqc_data/multiqc_data.json"

run_real trimmed true
default_salmon=$(find "$tmp_dir/work-default" -type f -name .command.sh -exec grep -l 'salmon quant' {} \; | head -n 1)
grep -q 'Synthetic_S1_L001_R1_001.fastq.gz' "$default_salmon"
grep -q 'Synthetic_S1_L002_R1_001.fastq.gz' "$default_salmon"
if grep -q 'trimmed_' "$default_salmon"; then
  echo 'Default Salmon run received trimmed FASTQs' >&2
  exit 1
fi
python3 - "$tmp_dir/work-default" "$tmp_dir/work-trimmed" <<'PY'
import gzip
import json
import sys
from pathlib import Path

default_work, trimmed_work = map(Path, sys.argv[1:])
def reports(work):
    return [json.loads(path.read_text()) for path in work.rglob("*fasterp*.json") if not path.is_symlink()]

default_reports = reports(default_work)
assert len(default_reports) == 2
for report in default_reports:
    before = report["summary"]["before_filtering"]
    after = report["summary"]["after_filtering"]
    assert before["total_reads"] == after["total_reads"]
    assert before["total_bases"] == after["total_bases"]

trimmed_reports = reports(trimmed_work)
assert len(trimmed_reports) == 2
for report in trimmed_reports:
    before = report["summary"]["before_filtering"]
    after = report["summary"]["after_filtering"]
    assert before["total_reads"] == after["total_reads"]
    assert after["total_bases"] < before["total_bases"]

trimmed_reads = sorted(path for path in trimmed_work.rglob("*trimmed*R1*.fastq.gz") if not path.is_symlink())
assert len(trimmed_reads) == 2
with gzip.open(trimmed_reads[0], "rt") as reads:
    header, sequence = reads.readline(), reads.readline().strip()
assert len(sequence) == 60
assert "AGATCGGAAGAGC" not in sequence
PY

trim_trace="$tmp_dir/results-trimmed/pipeline_info/execution_trace.tsv"
trim_salmon=$(find "$tmp_dir/work-trimmed" -type f -name .command.sh -exec grep -l 'salmon quant' {} \; | head -n 1)
grep -q 'trimmed_' "$trim_salmon"
grep -q 'Synthetic_S1_L001_R1_001.fastq.gz' "$trim_salmon"
grep -q 'Synthetic_S1_L002_R1_001.fastq.gz' "$trim_salmon"
test "$(awk -F '\\t' '$3 == "SALMON_QUANT" {n++} END {print n+0}' "$trim_trace")" -eq 1
test -s "$tmp_dir/results-trimmed/salmon/Synthetic/quant.sf"
grep -q 'fastp' "$tmp_dir/results-trimmed/qc/multiqc/multiqc_data/multiqc_data.json"
grep -q 'seqkit' "$tmp_dir/results-trimmed/qc/multiqc/multiqc_data/multiqc_data.json"

run_real reused false
grep -q 'Reusing immutable reference cache' "$tmp_dir/reused.log"
test "$(awk -F '\\t' '$3 == "SALMON_INDEX" {n++} END {print n+0}' "$tmp_dir/results-reused/pipeline_info/execution_trace.tsv")" -eq 0
test "$(cat "$tmp_dir/cache/legacy-cache/marker")" = 'legacy cache'

echo 'real workflow tests passed'
