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

Use a directory containing the required GENCODE reference files, or add `--download_reference true` to fetch missing ones. Check the [samplesheet format](inputs.md) or use `--fastq_dir` for automatic discovery.

## Run and interpret

- **Choose a runtime:** [Install with Apptainer or Docker](installation.md), [run on Slurm](hpc-apptainer.md), or [build a local SIF](installation.md#dependency-image).
- **Check the reference:** [See what goes into the Salmon index and when it is rebuilt](reference-cache.md).
- **Review the results:** [Find the MultiQC report, Salmon estimates, and tximport matrices](outputs.md). See [troubleshooting](troubleshooting.md) if a run fails.

[Release notes](https://github.com/Thokas99/simple-nextflow-salmon/releases)
