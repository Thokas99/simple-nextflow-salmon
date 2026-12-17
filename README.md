<h1 align="center">sns</h1>

<p align="center">Paired-end bulk RNA-seq quantification with Salmon, as one resumable command.</p>

<p align="center">
  <a href="https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/Thokas99/simple-nextflow-salmon/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/Thokas99/simple-nextflow-salmon?display_name=tag&sort=semver"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-blue.svg"></a>
  <a href="https://github.com/users/Thokas99/packages/container/package/sns"><img alt="Image on GHCR" src="https://img.shields.io/badge/image-ghcr.io%2Fthokas99%2Fsns-blue"></a>
</p>

<p align="center"><a href="https://thokas99.github.io/simple-nextflow-salmon/">Documentation</a> · <a href="CHANGELOG.md">Changelog</a></p>

`sns` takes paired-end FASTQs to transcript and gene-level estimates against a GENCODE 50 / GRCh38.p14 full-decoy Salmon index. It does not test for differential expression.

> Migrating from v0.6.x: the Nextflow workflow was replaced by this Rust CLI in v0.7.0. Options and output paths changed; the [changelog](CHANGELOG.md) has the mapping.

## Why sns

- **One compiled binary** instead of a JVM and Nextflow. The scientific tools (Salmon, FastQC-Rust, fasterp, MultiQC, R with tximport) are still external programs, available as an Apptainer image or a pixi environment.
- **Resume per step.** Each step records a hash of its tool versions, parameters and inputs; a rerun skips the steps that still match.
- **Provenance.** `pipeline_info/run_provenance.json` records the command, versions, reference identity and the SHA-256 of the result files.
- **`sns doctor`.** Reports tool and R package versions, cores, memory (cgroup-aware), open-file limits and the container environment before you start.

## Quick start

```bash
apptainer pull sns.sif oras://ghcr.io/thokas99/sns:0.7.0
apptainer exec sns.sif sns doctor
apptainer exec sns.sif sns run --fastq-dir fastq --download --outdir results
```

The first `sns run` downloads GENCODE 50 and GRCh38.p14 into `reference/GRCh38_GENCODE/raw`, then builds the Salmon index once; the full-human build was given 32 GB of memory in v0.6. Later runs reuse the cached index. `--fastq-dir` finds lanes by file name; pass `--samplesheet` instead for an explicit `sample,fastq_1,fastq_2` CSV (see [inputs](docs/inputs.md)).

## Workflow

```mermaid
flowchart LR
    V["Validate samplesheet"] --> I["Salmon index (cached)"]
    V --> Q["FastQC and fasterp, per lane"]
    I --> S["Salmon, per sample"]
    Q -.->|"trimmed reads, only with --trim"| S
    S --> T["tximport"]
    T --> M["Summary and metrics"]
    M --> R["MultiQC"]
    R --> P["Provenance"]
```

## Install

<details>
<summary>Prebuilt image (oras pull)</summary>

Release tags publish the Apptainer image to GHCR. Apptainer 1.6 or later is required.

```bash
apptainer pull sns.sif oras://ghcr.io/thokas99/sns:0.7.0
apptainer exec sns.sif sns doctor
```

Apptainer mounts your home directory, `/tmp` and the current directory; add `--bind /data` for FASTQs or references elsewhere.

</details>

<details>
<summary>Build from <code>apptainer/sns.def</code></summary>

The recipe pins its base images by digest and every tool by exact version, and builds `sns` from the checkout. The image is about 700 MB and the build needs network access to conda-forge, bioconda and crates.io.

```bash
git clone https://github.com/Thokas99/simple-nextflow-salmon.git
cd simple-nextflow-salmon
bash scripts/build_sif.sh sns.sif
apptainer exec sns.sif sns doctor
```

</details>

<details>
<summary>pixi</summary>

The locked environment (`pixi.toml`, `pixi.lock`) is linux-64 only.

```bash
pixi install --locked
pixi run install-tools    # tximport 1.42.0, FastQC-Rust, fasterp and sns
pixi run sns doctor
```

</details>

Details and the pinned versions are in [installation](docs/installation.md).

## Outputs

```text
results/
  qc/fastqc/<sample>_<R1 stem>/    FastQC-Rust, one directory per read pair
  qc/fasterp/<sample>_<R1 stem>/   fasterp JSON and HTML, one per read pair
  qc/metrics/                      salmon_metrics.tsv and the MultiQC custom-content JSON
  qc/multiqc/                      multiqc_report.html and multiqc_data/
  salmon/<sample>/                 quant.sf, aux_info/, logs/
  tximport/                        gene-level matrices and salmon_gene_tximport.rds
  summary/                         sample, gene and estimated-count summaries
  pipeline_info/                   normalized samplesheet, software versions, run provenance
  .sns/                            done markers and tool logs (not results)
```

See [outputs](docs/outputs.md) for how to read each file.

## Resume and provenance

Each step writes to a temporary directory, moves it into place and then writes a done marker under `.sns/steps/`. The marker holds a hash of the tool versions, parameters, reference cache key and input FASTQs (path, size and modification time), so a rerun skips unchanged steps and reruns only what depends on a change. `--force` ignores the markers. See [running](docs/running.md#resume) and [outputs](docs/outputs.md#provenance).

> [!WARNING]
> Slurm support (`sns slurm`, `sns quant`, `sns aggregate`) is experimental. Known gaps:
> - It has not been run on a real cluster.
> - `$LOCALSCRATCH` is added to `APPTAINER_BIND` but was never run inside Apptainer.
> - `#SBATCH` paths must not contain spaces.
> - The memory and time defaults are not measured.
>
> See [Slurm](docs/slurm.md). Single-node `sns run` is the supported path.

## Platforms

Linux x86-64 is the tested platform: CI and the image run there, and the pixi lock covers linux-64 only. Apptainer is Linux software. The Rust code has a macOS branch for memory detection, but `sns` and the tool environment have not been built or tested on macOS.

## Development and citation

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

The default tests use stub tools; see [contributing](CONTRIBUTING.md) and the [release procedure](docs/release.md). Cite `sns` with [`CITATION.cff`](CITATION.cff), and cite the tools your analysis used.

## Acknowledgements

`sns` runs and depends on [Salmon](https://github.com/COMBINE-lab/salmon), [FastQC-Rust](https://github.com/ewels/FastQC-Rust), [fasterp](https://github.com/drbh/fasterp), [MultiQC](https://multiqc.info/) and [tximport](https://bioconductor.org/packages/tximport/). The design of `sns index` follows guidance from [simpleaf](https://github.com/COMBINE-lab/simpleaf).
