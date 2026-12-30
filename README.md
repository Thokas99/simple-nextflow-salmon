<h1 align="center">sns</h1>

<p align="center">Paired-end bulk RNA-seq QC and Salmon quantification from the command line.</p>

<p align="center">
  <a href="https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/Thokas99/simple-nextflow-salmon/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/Thokas99/simple-nextflow-salmon?display_name=tag&sort=semver"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-blue.svg"></a>
</p>

<p align="center"><a href="https://thokas99.github.io/simple-nextflow-salmon/">Documentation</a> · <a href="CHANGELOG.md">Changelog</a></p>

`sns` is a Rust CLI for paired-end bulk RNA-seq. It checks read quality with FastQC-Rust and fasterp, estimates transcript abundance with Salmon using a GENCODE 50 / GRCh38.p14 full-decoy index, and summarizes estimates at the gene level with tximport. It generates count summaries and a MultiQC report. It does not test for differential expression.

The Apptainer image and pixi environment provide the tools the CLI runs.

> Coming from v0.6.x? v0.7.0 replaced the Nextflow workflow with this CLI. Options and output paths changed; see the [changelog](CHANGELOG.md).

## Install

On Linux x86-64 with [Apptainer](https://apptainer.org/) 1.6 or later, pull the v0.7.3 image:

```bash
apptainer pull sns.sif oras://ghcr.io/thokas99/sns:0.7.3 &&
apptainer exec sns.sif sns doctor
```

`sns doctor` reports tool versions and available resources. For build requirements or the locked [pixi](https://pixi.sh) alternative, see [Installation](https://thokas99.github.io/simple-nextflow-salmon/installation/).

## First run

```bash
apptainer exec sns.sif sns run --fastq-dir fastq --download --outdir results
```

`sns` pairs FASTQs by filename; use `--samplesheet` (`sample,fastq_1,fastq_2`) to specify pairs. Repeated sample IDs are treated as technical lanes of one library. `--download` fetches the GENCODE files and verifies them against GENCODE's `MD5SUMS`. The first run builds the Salmon index if it is not cached; the full human index build used 32 GB of memory in v0.6.

Start with `results/qc/multiqc/multiqc_report.html`. Transcript estimates are in `results/salmon/`, gene estimates in `results/tximport/`, and `results/pipeline_info/run_provenance.json` records versions, parameters and result checksums. Rerunning the same command reuses the index and skips steps whose tools, parameters and inputs have not changed.

![Workflow from FASTQ input through read QC, Salmon quantification, tximport gene-level estimates, and a MultiQC report.](docs/assets/workflow.svg)

## Documentation

- [Quick start](https://thokas99.github.io/simple-nextflow-salmon/quickstart/) for setup and a guided first run
- [Command reference](https://thokas99.github.io/simple-nextflow-salmon/run-command/) for run options
- [Inputs](https://thokas99.github.io/simple-nextflow-salmon/inputs/) and [outputs](https://thokas99.github.io/simple-nextflow-salmon/outputs/)
- [Troubleshooting](https://thokas99.github.io/simple-nextflow-salmon/troubleshooting/)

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
