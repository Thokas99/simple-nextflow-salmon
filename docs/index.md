# Quick start

`sns` runs paired-end bulk RNA-seq quantification: read QC with FastQC-Rust and fasterp, optional adapter trimming, Salmon, gene-level tximport estimates, count summaries and a MultiQC report. It does not test for differential expression.

1. [Install the tools](installation.md) with the Apptainer image or pixi, and check them:

   ```bash
   sns doctor
   ```

2. Describe the reads in a [samplesheet](inputs.md), or let `sns` discover them with `--fastq-dir`.

3. Build the Salmon index once. `--download` fetches the GENCODE 50 / GRCh38.p14 files and checks them against GENCODE's `MD5SUMS`:

   ```bash
   sns index --reference-dir reference/GRCh38_GENCODE/raw --download
   ```

4. Quantify:

   ```bash
   sns run --samplesheet samplesheet.csv --reference-dir reference/GRCh38_GENCODE/raw --outdir results
   ```

Run the same command again after an interruption or a change: only the steps whose inputs changed are repeated. See [Running sns](running.md) for the options and [Outputs](outputs.md) for the results.

With the image, prefix each command with `apptainer exec sns.sif`.
