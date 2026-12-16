# simple-nextflow-salmon

[![CI](https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml/badge.svg)](https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/Thokas99/simple-nextflow-salmon?display_name=tag&sort=semver)](https://github.com/Thokas99/simple-nextflow-salmon/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Nextflow](https://img.shields.io/badge/Nextflow-%E2%89%A526.10.8-23aa62)](https://www.nextflow.io/)
[![Apptainer / Docker](https://img.shields.io/badge/runtime-Apptainer%20%2F%20Docker-2496ED)](https://www.nextflow.io/docs/latest/container.html)
[![GHCR image](https://img.shields.io/badge/image-GHCR-2496ED?logo=docker&logoColor=white)](https://github.com/Thokas99/simple-nextflow-salmon/pkgs/container/simple-nextflow-salmon)
[![Citation](https://img.shields.io/badge/citation-CFF-orange)](CITATION.cff)

`simple-nextflow-salmon` processes paired-end bulk RNA-seq reads with Nextflow. Salmon estimates transcript abundance by selective alignment against a full-decoy index, and tximport summarizes the estimates at gene level. The workflow collects read QC with FastQC-Rust, fasterp, and SeqKit and combines it with quantification metrics in MultiQC. It does not test for differential expression.

```mermaid
flowchart LR
  A[FASTQs] --> B[FastQC-Rust]
  A --> C[fasterp QC / optional trimming]
  A --> D[SeqKit stats]
  A --> E[Salmon full-decoy quant]
  B --> F[MultiQC]
  C --> F
  D --> F
  E --> F
  E --> G[tximport]
  G --> H[RNA QC]
  H --> F
```

The diagram shows the default read routing. With `--trim true`, fasterp sends the adapter-trimmed pairs to Salmon; FastQC-Rust and SeqKit still inspect the original reads.

## Quick start

Install Java 17 or later and Nextflow 26.10.8 or later on the host. Run the scientific tools in Apptainer or Docker.

Use the commands below for a published tag with a matching GHCR image. For a checkout without a published image, [build a local Apptainer SIF](docs/installation.md#dependency-image) and pass its absolute path with `--container_image`.

Run with automatic FASTQ discovery:

```bash
NXF_ANSI_LOG=0 nextflow run Thokas99/simple-nextflow-salmon \
  -r v0.6.0 -profile apptainer \
  --fastq_dir /data/fastqs \
  --reference_dir /data/reference/GRCh38_GENCODE/raw \
  --outdir results
```

Or provide an explicit samplesheet:

```bash
NXF_ANSI_LOG=0 nextflow run Thokas99/simple-nextflow-salmon \
  -r v0.6.0 -profile apptainer \
  --samplesheet samplesheet.csv \
  --reference_dir /data/reference/GRCh38_GENCODE/raw \
  --outdir results
```

Use `-profile docker` instead when Docker is available. For Slurm, combine profiles: `-profile apptainer,slurm`.

To trim adapters without quality, length, or polyG filtering, add `--trim true`. The default `--trim false` runs fasterp QC only and sends the original FASTQs to Salmon.

To run a local checkout with the published image:

```bash
NXF_ANSI_LOG=0 nextflow run . -profile apptainer \
  --fastq_dir /data/fastqs \
  --reference_dir /data/reference/GRCh38_GENCODE/raw \
  --outdir results
```

`NXF_ANSI_LOG=0` (equivalent to `-ansi-log false`) disables Nextflow's animated ANSI status display and produces ordinary line-oriented logs. This is useful for `nohup`, log files, HPC schedulers, and long sequencing runs.

Run `nextflow run . --help` to list parameters or `nextflow run . --version` to check the workflow version. Set CPU and memory limits in `nextflow.config`. Add `--validate_only true` to check the inputs and reference cache without running QC or quantification.

For a detached background run:

```bash
NXF_ANSI_LOG=0 nohup nextflow run Thokas99/simple-nextflow-salmon \
  -r v0.6.0 -profile apptainer \
  --fastq_dir /data/fastqs \
  --reference_dir /data/reference/GRCh38_GENCODE/raw \
  --outdir results \
  > salmon-run.log 2>&1 &
echo $!
```

Follow progress with `tail -f salmon-run.log`. `nohup` keeps the process running after the terminal disconnects; `> salmon-run.log 2>&1 &` sends output to a file and backgrounds the command.

## Input

Use exactly one of `--fastq_dir` and `--samplesheet`.

Automatic discovery accepts `.fastq`, `.fastq.gz`, `.fq`, and `.fq.gz` files. Select `--fastq_naming auto|illumina|mgi|simple`:

- `simple`: `SAMPLE_R1.fastq.gz`, `SAMPLE_R2.fastq.gz`
- `illumina`: `SAMPLE_S1_L001_R1_001.fastq.gz`, with lanes and chunks grouped under `SAMPLE`
- `mgi`: `V350387909_L01_UDB001_1.fq.gz`, with lanes grouped under `UDB001`

`auto` accepts only unambiguous supported names. Orphan mates, duplicate assignments, duplicate rows, unsafe sample IDs, basename collisions, and mixed naming conventions fail with file-specific errors. Technical lanes are represented by repeated sample rows.

An explicit samplesheet is a CSV with this header and one row per FASTQ pair:

```csv
sample,fastq_1,fastq_2
UDB001,/data/fastqs/UDB001_R1.fastq.gz,/data/fastqs/UDB001_R2.fastq.gz
```

The workflow writes the resolved read-to-sample mapping to `results/pipeline_info/resolved_samplesheet.csv`, under the directory you set with `--outdir`. See the [input rules](docs/inputs.md) for relative paths and Apptainer mounts.

## Reference

For the defaults (`--gencode_release 50 --genome_patch 14`), provide:

```text
/data/reference/GRCh38_GENCODE/raw/
├── gencode.v50.transcripts.fa.gz
├── GRCh38.p14.genome.fa.gz
└── gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz
```

### Manual reference setup

Download those three files from the official [GENCODE human releases](https://www.gencodegenes.org/human/) FTP directory for the selected release, and keep them under `--reference_dir` with the exact filenames above. The corresponding official checksum file is `MD5SUMS` in the same [EBI release directory](https://ftp.ebi.ac.uk/pub/databases/gencode/Gencode_human/release_50/).

### Automatic reference setup

Missing files can be downloaded explicitly from the official EBI GENCODE source and verified against `MD5SUMS`:

```bash
NXF_ANSI_LOG=0 nextflow run Thokas99/simple-nextflow-salmon \
  -r v0.6.0 -profile apptainer \
  --fastq_dir /data/fastqs \
  --reference_dir /data/reference/GRCh38_GENCODE/raw \
  --download_reference true \
  --outdir results
```

Downloads are opt-in. The workflow discards failed downloads and leaves existing nonempty reference files in place.

The Salmon index cache is keyed by the SHA-256 hashes of the transcript, genome, and annotation files; the reference, pipeline, Salmon, and SeqKit versions; and the index k-mer and options. A valid matching index is reused. Changing one of these inputs produces a new cache key. The workflow never overwrites an existing entry; see [reference caching](docs/reference-cache.md) for rebuild instructions.

## Outputs

```text
results/
├── qc/{fastqc,fasterp,seqkit,multiqc}/
├── qc/salmon_metrics.tsv
├── salmon/<sample>/quant.sf
├── tximport/
├── summary/sample_count_summary.tsv
└── pipeline_info/{resolved_samplesheet.csv,run_provenance.json,software_versions.tsv,...}
```

In Salmon's `quant.sf`, `NumReads` is an estimated fragment count and may be fractional. TPM is a within-sample abundance measure. Effective length accounts for fragment length. tximport aggregates transcript estimates with `countsFromAbundance = "no"` and writes gene-level matrices, annotation, `tx2gene`, and the complete `salmon_gene_tximport.rds` object. Use the RDS when downstream tools need abundances and effective lengths as well as counts.

`pipeline_info/software_versions.tsv` records the container identifier and the Nextflow, FastQC-Rust, fasterp, SeqKit, Salmon, MultiQC, Python, R, and tximport versions. Adapter-trimmed FASTQs stay in the Nextflow work directory and feed Salmon only with `--trim true`.

## QC and MultiQC

MultiQC reads FastQC-Rust, the fastp-compatible fasterp reports, SeqKit, and Salmon output. Salmon supplies the processed and mapped fragment counts, mapping percentage, detected library type, fragment-length statistics, and version. The workflow adds two gene-level metrics after tximport: `Estimated library` and `Detected genes`.

Use these values to review the run. The workflow does not filter samples or assign pass/fail labels.

## Containers and execution profiles

Use Apptainer for local or HPC runs. Apptainer and Docker can use the same published OCI image, `ghcr.io/thokas99/simple-nextflow-salmon:0.6.0`. The workflow also has a `singularity` profile. The executor is local unless you add `slurm`.

```bash
nextflow run . -profile apptainer,slurm \
  --samplesheet samplesheet.csv --reference_dir /data/reference/raw
```

Docker and the native Apptainer builder share the base image digests, pinned dependencies, and build steps. Use `bash scripts/build_sif.sh` with a new `.sif` output path to build without Docker or BuildKit. Nextflow does not create Conda environments at run time.

## Reproducibility

Record the release tag or commit used for a run. Keep the raw references, resolved samplesheet, reference-cache manifest, provenance, execution trace, and tximport RDS with the results. Use `-resume` to reuse completed tasks after an interrupted run.

## Citation

See [`CITATION.cff`](CITATION.cff). Cite Salmon, tximport, FastQC-Rust, fasterp, SeqKit, MultiQC, and Nextflow as appropriate for your analysis.

## Development

```bash
python3 -m unittest discover -s tests -p 'test_*.py'
bash tests/test_validation.sh
docker build -t ghcr.io/thokas99/simple-nextflow-salmon:0.6.0 -f Containerfile .
SNS_TEST_PROFILE=docker,ci bash tests/test_stub_workflow.sh
SNS_TEST_PROFILE=docker,ci bash tests/test_real_workflow.sh
NXF_SYNTAX_PARSER=v2 nextflow lint .
git diff --check
```

To test with a local SIF, use `SNS_TEST_PROFILE=apptainer,ci` and set `SNS_TEST_IMAGE` to its absolute path before running the stub and real workflow tests. The synthetic fixtures check read routing, cache reuse, and report generation. They do not measure quantification accuracy on biological samples.

See [installation](docs/installation.md), [input rules](docs/inputs.md), [local execution](docs/local-execution.md), and [release procedure](docs/release.md).
