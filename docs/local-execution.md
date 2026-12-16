# Local and Slurm execution

Run locally with the recommended Apptainer profile:

```bash
NXF_ANSI_LOG=0 nextflow run . -profile apptainer \
  --fastq_dir /data/fastqs --reference_dir /data/reference/raw --outdir results
```

Docker uses the same pinned image with `-profile docker`. Nextflow and Java run on the host; all scientific processes use the image in `nextflow.config`.

For Slurm, combine profiles:

```bash
NXF_ANSI_LOG=0 nextflow run . -profile apptainer,slurm \
  --samplesheet samplesheet.csv --reference_dir /data/reference/raw --outdir results
```

The scheduler uses the CPU and memory values in `nextflow.config`. Override process-specific resource parameters as needed. Set `--reference_cache_dir` to a persistent shared path when jobs run across nodes. Keep the Apptainer cache on shared storage visible to compute nodes.

## Check and resume runs

- Before a full run, add `--validate_only true` and write to a separate preflight output directory. Check the resolved samplesheet and the reported reference-cache status. This does not run QC or quantification.
- For a reproducible run, use a release tag or record the checkout commit. Keep the launch config, parameter values, and [run metadata](outputs.md#rerun-record) with the results.
- After an interruption, reuse the same launch and work directories and add `-resume` to reuse completed tasks. Use `NXF_ANSI_LOG=0` for line-oriented logs.
