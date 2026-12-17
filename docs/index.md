# Welcome to the sns documentation

`sns` is a command-line tool for paired-end bulk RNA-seq. It runs read QC (FastQC-Rust, fasterp), Salmon quantification against a GENCODE 50 / GRCh38.p14 full-decoy index, gene-level tximport estimates, count summaries and a MultiQC report. It does not test for differential expression.

`sns` is one Rust binary that runs these tools and records what it ran. The tools themselves come from an Apptainer image or a pixi environment.

## Where to start

- **Getting started.** [Installation](installation.md), then the [Quick start](quickstart.md).
- **Commands.** One page per command, each ending with its full `--help` output: [doctor](doctor-command.md), [samplesheet](samplesheet-command.md), [index](index-command.md), [run](run-command.md) and [slurm](slurm-command.md) (which also covers `quant` and `aggregate`).
- **Guides.** [FASTQs and samplesheets](inputs.md), [Reference cache](reference-cache.md), [Resume and provenance](resume.md), [Outputs](outputs.md) and [Troubleshooting](troubleshooting.md).

## What a run does

1. Validates the samplesheet before any tool starts.
2. Builds or reuses the Salmon index.
3. Runs FastQC-Rust and fasterp per read pair; fasterp only reports unless `--trim` is set.
4. Runs Salmon per sample, with all lanes of a sample together.
5. Imports the estimates with tximport, writes summaries and metrics, and builds the MultiQC report.
6. Writes `pipeline_info/run_provenance.json` with the command, versions, reference identity and result checksums.

## Limits

- Linux x86-64 is the only tested platform. macOS has not been built or tested.
- Slurm support is [experimental](slurm-command.md) and has not been run on a real cluster.
- The default tests use stub tools and synthetic reads. They cover execution, resume and report generation, not quantification accuracy.
