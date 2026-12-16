# Changelog

All notable changes follow [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [Unreleased]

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

[Unreleased]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.6.1...HEAD
[0.6.1]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.5.0...v0.6.1
[0.5.0]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/Thokas99/simple-nextflow-salmon/compare/v0.2.1...v0.3.0
