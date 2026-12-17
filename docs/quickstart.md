# Quick start

This page assumes `sns doctor` passes; see [Installation](installation.md). With the image, prefix each command with `apptainer exec sns.sif`.

1. Describe the reads in a [samplesheet](inputs.md), or let `sns` discover them with `--fastq-dir`.

2. Build the Salmon index once (optional: `sns run` does the same step first). `--download` fetches the GENCODE 50 / GRCh38.p14 files and checks them against GENCODE's `MD5SUMS`:

   ```bash
   sns index --reference-dir reference/GRCh38_GENCODE/raw --download
   ```

3. Quantify:

   ```bash
   sns run --samplesheet samplesheet.csv --reference-dir reference/GRCh38_GENCODE/raw --outdir results
   ```

4. Open `results/qc/multiqc/multiqc_report.html`, then read [Outputs](outputs.md).

Run the same command again after an interruption or a change: only the steps whose inputs changed are repeated. See [run command](run-command.md) for the options and [Resume and provenance](resume.md) for how steps are skipped.
