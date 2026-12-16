# Run paired-end RNA-seq

`simple-nextflow-salmon` checks read quality, quantifies transcripts with Salmon, and summarizes estimates at gene level with tximport. It does not test for differential expression.

Install **Java 17+**, **Nextflow 26.10.8+**, and **Apptainer** on the launch host. From the directory containing your samplesheet, run:

```bash
nextflow run Thokas99/simple-nextflow-salmon \
  -r v0.6.1 -profile apptainer \
  --samplesheet samplesheet.csv \
  --reference_dir /data/reference/raw \
  --outdir results
```

Point `--reference_dir` at the [required GENCODE files](reference-cache.md#reference-files), or add `--download_reference true` to fetch missing files. For an input check before quantification, add `--validate_only true` and use a separate output directory. Review the resolved samplesheet before the full run.

## Run and interpret

1. [Prepare paired FASTQs](inputs.md). Give all technical lanes from the same biological sample the same sample ID.
2. [Choose a runtime](installation.md). Use Apptainer or Docker locally, or [run on Slurm](hpc-apptainer.md).
3. [Review the results](outputs.md). Start with MultiQC and retain the tximport RDS, resolved samplesheet, and run metadata.

[Release notes](https://github.com/Thokas99/simple-nextflow-salmon/releases)
