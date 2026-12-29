# Quick start

Pull `sns.sif` and run `sns doctor` as shown in [Installation](installation.md). Run the commands below from the directory containing `sns.sif`. For Pixi, replace `apptainer exec sns.sif` with `pixi run`.

1. Put FASTQs in `fastq/` for automatic discovery, or prepare a [samplesheet](inputs.md) and replace `--fastq-dir fastq` with `--samplesheet samplesheet.csv`.

2. Run the pipeline. `--download` fetches the GENCODE 50 / GRCh38.p14 files and checks them against GENCODE's `MD5SUMS`:

   ```bash
   apptainer exec sns.sif sns run --fastq-dir fastq --download --outdir results
   ```

3. Open `results/qc/multiqc/multiqc_report.html`, then read [Outputs](outputs.md).

To build the Salmon index separately (optional; `sns run` builds it when needed):

```bash
apptainer exec sns.sif sns index --reference-dir reference/GRCh38_GENCODE/raw --download
```

Run the same command again after an interruption or a change: only the steps whose inputs changed are repeated. See [run command](run-command.md) for the options and [Resume and provenance](resume.md) for how steps are skipped.
