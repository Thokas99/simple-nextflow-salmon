<h1 align="center">sns</h1>

<p align="center">Paired-end bulk RNA-seq QC and Salmon quantification from the command line.</p>

<p align="center">
  <a href="https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/Thokas99/simple-nextflow-salmon/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/Thokas99/simple-nextflow-salmon?display_name=tag&sort=semver"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-blue.svg"></a>
</p>

<p align="center"><a href="https://thokas99.github.io/simple-nextflow-salmon/">Documentation</a> · <a href="CHANGELOG.md">Changelog</a></p>

`sns` takes paired-end FASTQs to transcript- and gene-level estimates. It runs FastQC-Rust and fasterp for read QC, Salmon against a GENCODE 50 / GRCh38.p14 full-decoy index, tximport, count summaries and MultiQC. It does not test for differential expression.

The Rust binary orchestrates these tools; it does not replace them. Salmon, FastQC-Rust, fasterp, MultiQC and R (with tximport) come from an Apptainer image or a pixi environment.

> Coming from v0.6.x? v0.7.0 replaced the Nextflow workflow with this CLI. Options and output paths changed; see the [changelog](CHANGELOG.md).

## Install

With [Apptainer](https://apptainer.org/) 1.6 or later (Linux):

```bash
apptainer pull sns.sif oras://ghcr.io/thokas99/sns:0.7.0
apptainer exec sns.sif sns doctor
```

`sns doctor` lists the tool versions and the resources it sees. Alternatives are building the image from `apptainer/sns.def` or using the locked [pixi](https://pixi.sh) environment; see [Installation](https://thokas99.github.io/simple-nextflow-salmon/installation/).

## Use

```bash
apptainer exec sns.sif sns run --fastq-dir fastq --download --outdir results
```

- `--fastq-dir` finds paired FASTQs by file name. Pass `--samplesheet` (`sample,fastq_1,fastq_2`) to state the mapping explicitly. Repeated sample IDs are treated as technical lanes of one library.
- `--download` fetches the GENCODE files and checks them against GENCODE's `MD5SUMS`. The first run builds the Salmon index (32 GB of memory was used for the full-human build in v0.6); later runs reuse it.
- Rerunning the same command skips the steps whose tools, parameters and inputs are unchanged.

Open `results/qc/multiqc/multiqc_report.html` first. Estimates are in `results/salmon/` (transcripts) and `results/tximport/` (genes), and `results/pipeline_info/run_provenance.json` records the versions, parameters and result checksums.

## Details

| Section | Pages |
| --- | --- |
| Getting started | [Installation](https://thokas99.github.io/simple-nextflow-salmon/installation/), [Quick start](https://thokas99.github.io/simple-nextflow-salmon/quickstart/) |
| Commands | [doctor](https://thokas99.github.io/simple-nextflow-salmon/doctor-command/), [samplesheet](https://thokas99.github.io/simple-nextflow-salmon/samplesheet-command/), [index](https://thokas99.github.io/simple-nextflow-salmon/index-command/), [run](https://thokas99.github.io/simple-nextflow-salmon/run-command/), [slurm](https://thokas99.github.io/simple-nextflow-salmon/slurm-command/) |
| Guides | [FASTQs and samplesheets](https://thokas99.github.io/simple-nextflow-salmon/inputs/), [Reference cache](https://thokas99.github.io/simple-nextflow-salmon/reference-cache/), [Resume and provenance](https://thokas99.github.io/simple-nextflow-salmon/resume/), [Outputs](https://thokas99.github.io/simple-nextflow-salmon/outputs/), [Troubleshooting](https://thokas99.github.io/simple-nextflow-salmon/troubleshooting/) |

## Status and limits

- **Platform.** Linux x86-64 only: CI and the image run there, and the pixi lock covers linux-64. macOS has not been built or tested.
- **Slurm.** `sns slurm`, `sns quant` and `sns aggregate` are experimental and have not been run on a real cluster. Single-node `sns run` is the supported path. See [Slurm](docs/slurm-command.md).
- **Tests.** The default tests use stub tools and synthetic reads. They cover execution, resume and report generation, not quantification accuracy.
- **Resume.** Change detection uses FASTQ path, size and modification time, not contents. Use `--force` after replacing a file in place.

## Development

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

See [CONTRIBUTING](CONTRIBUTING.md) and the [release procedure](docs/release.md).

## Citation and acknowledgements

Cite `sns` with [`CITATION.cff`](CITATION.cff), and cite the tools your analysis used: [Salmon](https://github.com/COMBINE-lab/salmon), [FastQC-Rust](https://github.com/ewels/FastQC-Rust), [fasterp](https://github.com/drbh/fasterp), [MultiQC](https://multiqc.info/) and [tximport](https://bioconductor.org/packages/tximport/). The design of `sns index` follows guidance from [simpleaf](https://github.com/COMBINE-lab/simpleaf).

Released under the [MIT license](LICENSE).
