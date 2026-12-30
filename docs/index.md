# Welcome to the sns documentation

`sns` is a command-line tool for paired-end bulk RNA-seq. It runs read QC (FastQC-Rust, fasterp), Salmon quantification against a GENCODE 50 / GRCh38.p14 full-decoy index, gene-level tximport estimates, count summaries and a MultiQC report. It does not test for differential expression.

`sns` is one Rust binary that runs these tools and records what it ran. The tools themselves come from an Apptainer image or a pixi environment.

## Choose a path

- **Run your first analysis:** start with [Installation](installation.md), then follow the [Quick start](quickstart.md).
- **Prepare inputs:** see [FASTQs and samplesheets](inputs.md); the [samplesheet command](samplesheet-command.md) documents its accepted format.
- **Run or inspect a command:** use the full help references for [doctor](doctor-command.md), [samplesheet](samplesheet-command.md), [index](index-command.md), [run](run-command.md), and [slurm](slurm-command.md), which also covers `quant` and `aggregate`.
- **Find or interpret results:** see [Outputs](outputs.md), [Resume and provenance](resume.md), and [Reference cache](reference-cache.md).
- **Troubleshoot:** start with [Troubleshooting](troubleshooting.md).
- **Run on Slurm:** review the [experimental Slurm guide](slurm-command.md).

![Workflow from FASTQ input through read QC, Salmon quantification, tximport gene-level estimates, and a MultiQC report.](assets/workflow.svg)

The workflow validates the samplesheet before tools start, builds or reuses the Salmon index, runs FastQC-Rust and fasterp per read pair (fasterp only reports unless `--trim` is set), runs Salmon per sample with all lanes together, then imports estimates with tximport, writes summaries and metrics, creates the MultiQC report, and records the command, versions, reference identity and result checksums in `pipeline_info/run_provenance.json`.

## Limits

- Linux x86-64 is the only tested platform. macOS has not been built or tested.
- Slurm support is [experimental](slurm-command.md) and has not been run on a real cluster.
- The default tests use stub tools and synthetic reads. They cover execution, resume and report generation, not quantification accuracy.
