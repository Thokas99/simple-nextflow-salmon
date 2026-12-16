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

Use `--validate_only true` before expensive work, `-resume` after interruption, and `NXF_ANSI_LOG=0` for line-oriented logs.
