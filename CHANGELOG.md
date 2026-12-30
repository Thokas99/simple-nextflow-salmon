# Changelog

All notable changes follow [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.7.3] - 2026-12-30

### Added

- Validate an edited CSV with `sns samplesheet --check samplesheet.csv`. The command reports sample and read-pair counts and prints a run command.

### Changed

- Save an input snapshot for each `sns slurm` invocation. Array jobs read only their sample's CSV; aggregation uses the full snapshot. Submit using the path printed by `sns slurm`.
- Probe the Salmon version once per `run`, `quant`, or `aggregate` process without changing the reference cache identity.

## [0.7.2] - 2026-12-30

### Fixed

- Prevent concurrent runs from building the same Salmon index twice on an empty cache.

### Changed

- Read each FASTQ's first record once for format and mate-ID checks. Keep whole-samplesheet validation unchanged.

## [0.7.1] - 2026-12-29

### Changed

- Make the versioned Apptainer image the first install option in the README and Quick start. Keep local builds and Pixi as alternatives. Run `sns doctor` only after a successful pull.
- Read the version from `VERSION` in the release instructions.

### Included in the 0.7 series

- Show live step progress on stderr while keeping stdout and tool logs unchanged.
- Limit `sns quant --sample` FASTQ preflight to the selected sample. Keep whole-sheet validation and skip aggregate-only tool probes.
- Reuse the Salmon index and quant results after a GTF-only change while rerunning annotation-dependent steps. Preserve compatible markers from older runs.
- Reject failed tool version probes in `sns doctor` and check both R packages in one call.
- Check the release tag before starting the SIF build. Ignore local build and pipeline artifacts without removing tracked fixtures.

See [0.7.0](#070---2026-12-17) below for the full Nextflow migration, scientific defaults, and known limitations.

## [0.7.0] - 2026-12-17

`sns`, a Rust command-line tool, replaces the Nextflow workflow. The scientific defaults are unchanged (GENCODE 50 / GRCh38.p14 full-decoy Salmon index with k = 31, Salmon 2.13.0 with `--deterministic --seqBias --gcBias`, tximport 1.42.0 with `countsFromAbundance = "no"`), but the interface, the output layout and the image are not compatible with v0.6.x. Results were not compared against v0.6.1.

### Added

- Add the `sns` commands `samplesheet`, `index`, `run`, `doctor`, `quant`, `aggregate` and `slurm`.
- Add step-level resume to `sns run`. Each step writes a done marker holding a hash of its tool versions, parameters and inputs, and is skipped when it matches. `--force` reruns everything.
- Add run provenance: `pipeline_info/run_provenance.json` records the command, parameters, tool and R package versions, reference identity, which steps ran, and the SHA-256 of the result files.
- Add `sns doctor`, which reports tool versions, cores, memory, open-file limits and the execution environment. It warns when the memory is below 32 GB or the open-files soft limit is below 2048, the value simpleaf recommends for the index build.
- Add an immutable, content-addressed full-decoy Salmon index cache that is validated against what Salmon 2.13.0 writes. Salmon's output is kept in `salmon_index.log` inside the cache entry.
- Add a pixi environment (`pixi.toml`, `pixi.lock`) with the same pins as the image, and a task that installs tximport 1.42.0, FastQC-Rust, fasterp and `sns`.
- Add the experimental `sns quant`, `sns aggregate` and `sns slurm` for per-sample Slurm arrays.
- Add the Apptainer recipe `apptainer/sns.def`, and a `SIF` workflow that builds the image, runs `sns doctor` in it, and pushes it to GHCR as `ghcr.io/thokas99/sns:<version>` on release tags only. The workflow can also be started by hand, and then pushes nothing.
- Add `rustfmt.toml` and format the crate.

### Changed

- Replace the Nextflow workflow, its parameters and its profiles with command-line options (see "Migrating from 0.6.x"). Java and Nextflow are no longer required.
- Replace the Python scripts for samplesheets, reference download and Salmon metrics with native Rust ports. The R scripts are kept and embedded in the binary.
- Make `apptainer/sns.def` the only image recipe. It builds `sns` and the tools in a conda stage and copies only `/opt/sns` into a slim Debian 13 image (about 695 MB against 980 MB for the v0.6 image). `scripts/build_sif.sh` now only checks the recipe version against `VERSION` and builds it.
- Move the output layout (see "Migrating from 0.6.x").
- Update CI to run `cargo fmt --check`, clippy with warnings denied and `cargo test --locked`. The release workflow checks `VERSION`, `Cargo.toml`, `CITATION.cff`, the image label, this changelog and the README, then publishes a source archive.
- Pin every tool to its latest release as an exact version in the image recipe and in `pixi.lock`.

### Removed

- Remove SeqKit from the image and from the MultiQC report. FastQC-Rust and fasterp remain.
- Remove the Docker image and `Containerfile`, the Docker publication of the image, the Nextflow modules, configuration and schema, the Nextflow smoke tests, and the Python scripts and their tests.
- Remove `--validate_only`: validation runs first in `sns run` and stops before any tool starts.
- Remove Nextflow's execution report, timeline, trace and DAG, and per-process CPU and memory options.

### Fixed

- Send the output of `salmon index` to a log file in the cache entry instead of the terminal, as for the other steps. A failed build keeps the log beside the cache entries and prints its last lines.
- Write the SHA-256 memo of the reference files through a uniquely named temporary file and rename it into place, so concurrent runs sharing a cache cannot collide.

### Known limitations

- Slurm support (`sns slurm`, `quant`, `aggregate`) is experimental and has not been run on a real cluster. `$LOCALSCRATCH` is added to `APPTAINER_BIND` but this was never run inside Apptainer; `#SBATCH` paths must not contain spaces; the memory and time defaults are not measured.
- Results were not compared against v0.6.1.
- The pixi environment is linux-64 only.

### Migrating from 0.6.x

Resume is automatic: there is no `-resume`; `--force` ignores the done markers. Run `sns` on the host with the tools on `PATH`, or inside the image with `apptainer exec sns.sif sns run ...`. `-profile apptainer,slurm` corresponds to `sns slurm --sif sns.sif` (experimental).

| 0.6.x (Nextflow) | 0.7.0 (`sns`) |
| --- | --- |
| `--samplesheet`, `--fastq_dir`, `--fastq_naming`, `--outdir` | `--samplesheet`, `--fastq-dir`, `--fastq-naming`, `--outdir` |
| `--reference_dir`, `--reference_cache_dir` | `--reference-dir`, `--cache-dir` |
| `--gencode_release`, `--genome_patch`, `--salmon_k`, `--lib_type` | `--gencode-release`, `--genome-patch`, `--salmon-k` (`-k`), `--lib-type` |
| `--trim true` | `--trim` |
| `--download_reference true` | `--download` |
| `--validate_only true` | none; validation runs first |
| `--refresh_reference true` | none; the cache is content-addressed, so changed inputs give a new entry |
| `--container_image` | none; run inside the image, or pass `--sif` to `sns slurm` |
| `-resume` | automatic; `--force` reruns everything |
| `--<process>_cpus` | `--threads` (`-t`), one budget for all steps |
| `--<process>_memory` | none; `sns slurm` has `--index-mem`, `--quant-mem` and `--aggregate-mem` |
| `-profile docker`, `-profile apptainer` | none; run the image with Apptainer |
| `--help`, `--version` | `-h`, `-V` |

| 0.6.x output | 0.7.0 output |
| --- | --- |
| `qc/fastqc/*_fastqc.{html,zip}` | `qc/fastqc/<sample>_<R1 stem>/` |
| `qc/fasterp/*_fasterp_fastp.{json,html}` | `qc/fasterp/<sample>_<R1 stem>/` |
| `qc/seqkit/` | removed |
| `qc/salmon_metrics.tsv`, `qc/pipeline_rna_qc_mqc.json` | `qc/metrics/` |
| `pipeline_info/resolved_samplesheet.csv` | `pipeline_info/samplesheet.normalized.csv` |
| `pipeline_info/run_provenance.json`, `software_versions.tsv` | same paths |
| `pipeline_info/run_provenance.tsv`, `resolved_samplesheet.json` | removed |
| `pipeline_info/execution_{report,timeline,trace}`, `pipeline_dag.html` | removed |
| `salmon/<sample>/`, `tximport/`, `summary/`, `qc/multiqc/` | same paths |
| none | `.sns/` (done markers, tool logs; not results) |

## [0.6.1]

Changes since `v0.5.0`, including the unpublished `0.6.0` work.

### Added

- Add per-pair fasterp and SeqKit reports. MultiQC combines them with FastQC-Rust, Salmon, and gene-level QC so read and quantification metrics can be reviewed together. QC does not assign pass/fail labels.
- Add `--trim true` for adapter trimming before Salmon. Fasterp runs in QC-only mode by default and writes no read copies. When trimming is enabled, only Salmon receives trimmed reads; FastQC-Rust and SeqKit still inspect the originals. Quality, length, and polyG filters remain off.
- Build a local Apptainer SIF with `scripts/build_sif.sh` without Docker or BuildKit. The native builder and `Containerfile` use the same pinned base image digests, dependencies, and build steps. Pass an absolute SIF path with `--container_image`.
- Record the configured image identifier in run provenance and the software-version report. Record FastQC-Rust, fasterp, and SeqKit versions alongside the existing tools.
- Extend the synthetic smoke tests to check both trimming modes, lane grouping, QC reports, and cache reuse. Use `SNS_TEST_IMAGE` to test a local SIF. CI builds the OCI image and runs both stub and real workflows in it; release automation requires those checks before publishing to GHCR.

### Changed

- Replace Nextflow-managed Conda execution with one versioned scientific image. Java and Nextflow run on the host; Java 17+ and Nextflow 26.10.8+ are required. Use Apptainer or Docker locally, or combine `apptainer,slurm` on a cluster.
- Replace Java FastQC with FastQC-Rust 1.1.1 and add fasterp 0.4.0. Pin Salmon 2.13.0, SeqKit 2.14.0, MultiQC 1.35, and tximport 1.42.0 in the image.
- Shorten the README to the Apptainer quick start, common parameters, and output guide. Document the local image build and how to mount external FASTQs for Apptainer. Ignore generated run files, local images, and raw sequencing and reference data without hiding test fixtures.

### Fixed

- Run Docker tasks with the launch user's UID and GID so the host can read the published cache and clean up task directories.
- Stage workflow helpers and MultiQC configuration as task inputs so container jobs can read them without a project-wide bind.
- Publish complete reference-cache entries atomically. Copy the index contents instead of leaving links into disposable work directories, and refuse to overwrite an existing entry.

### Upgrading

- The first `0.6.1` run needs a fresh full-decoy index because the pipeline version is part of the cache key. Older entries remain untouched and available to their original versions.
- Explicit samplesheets, automatic FASTQ discovery, technical-lane grouping, and opt-in GENCODE downloads remain supported. Salmon still runs once per biological sample.
- Salmon's `NumReads` is an estimated fragment count, not a raw read tally. tximport still uses `countsFromAbundance = "no"` and writes gene-level matrices and the RDS object with counts, abundance, and effective lengths. Differential expression remains out of scope.

## [0.5.0] - 2026-08-24

### Added

- Constant-time first-record FASTQ preflight before FastQC.
- Runtime software version provenance in `pipeline_info/software_versions.tsv` and concise `--help`/`--version` output.
- Opt-in, checksum-verified official GENCODE reference downloads.

### Changed

- Missing references now fail with actionable official GENCODE instructions unless `--download_reference true` is explicitly supplied.
- Downloaded references use `.part` files, official `MD5SUMS` verification, and the existing validation and immutable cache fingerprinting path.

### Compatibility

- FASTQ auto-discovery, explicit samplesheets, Illumina/MGI/simple naming, technical replicate handling, full-decoy Salmon indexing, FastQC, Salmon, tximport, MultiQC, Conda/container profiles, and `--validate_only` remain supported.

## [0.4.0] - 2026-08-07

### Added

- Direct `--fastq_dir` input with conservative `auto`, Illumina, MGI, and simple pairing.
- Normalized `pipeline_info/resolved_samplesheet.csv` provenance for every run.
- Native Salmon MultiQC parsing and RNA-level estimated-library and detected-gene columns.

### Changed

- Salmon QC now reports native `meta_info.json` fields without relabeling or derived mapping rates.
- Technical lanes remain one Salmon quantification per biological sample while FastQC runs per pair.
- Conda/Micromamba is the documented execution path and CI/release runs use safe resource caps.

### Removed

- Redundant FASTQ fragment recounting and its QC denominator.
- Misleading custom Salmon alignment, quantification, and compatibility metrics.

## [0.3.1] - 2026-08-05

### Fixed

- Count paired-end input fragments explicitly with seqkit, validate R1/R2 record agreement, and sum technical lanes once per biological sample.
- Report Salmon 2.3.4 aligned and quantified strand-compatible fragments with explicit alignment, quantification, and compatibility rates and invariant checks.
- Replace misleading native Salmon legacy mapping labels in MultiQC with denominator-specific `Align %`, `Quant %`, and `Compat %` custom content.

### Compatibility

- Core Salmon quantification remains unchanged: Salmon 2.3.4, full-decoy selective alignment, automatic library detection, `--deterministic`, `--seqBias`, `--gcBias`, and tximport outputs are preserved.
- SnS 0.3.0 could display Salmon 2 compatibility statistics using legacy mapping terminology in MultiQC. This was a QC extraction/reporting problem, not evidence that quantification was incorrect.

## [0.3.0] - 2026-07-31

### Added

- Lane-aware, recursive samplesheet generation with preview, overwrite protection, and explicit lane-as-sample mode.
- Quoted-CSV validation, immutable SHA-256 reference caches, run provenance, Docker/Apptainer profiles, and real miniature workflow CI.
- `sample_count_summary.tsv`, maintained parameter schema, release automation, and repository community files.

### Changed

- Standard Illumina lane files now share the biological sample prefix before `_S<number>_L<lane>`.
- Reference caches are stored in fingerprinted subdirectories and are never automatically deleted.
- `gene_count_summary.tsv` is a deprecated compatibility copy of `sample_count_summary.tsv`; it will be removed before 1.0.0.
- Input validation is stricter and rejects ambiguous names, unsafe identifiers, repeated FASTQs, basename collisions, and shell-sensitive paths.

### Compatibility

- Scientific defaults remain Salmon 2.3.4, automatic library detection, `--deterministic`, `--seqBias`, `--gcBias`, and `countsFromAbundance = "no"`.
- Use `--lanes-as-samples` only to preserve the pre-0.3 generator behavior for detected lanes.

[Unreleased]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.5.0...v0.6.1
[0.5.0]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.2.1...v0.3.0
