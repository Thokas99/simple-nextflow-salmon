# HPC and Apptainer

Install Java 17+, Nextflow `>=26.10.8`, and Apptainer on the launch host. Run the pinned OCI image through Apptainer with the Slurm executor:

```bash
NXF_ANSI_LOG=0 nextflow run . -profile apptainer,slurm \
  --samplesheet samplesheet.csv \
  --reference_dir /shared/reference/raw --reference_cache_dir /shared/reference/cache \
  --outdir results
```

The image is `ghcr.io/thokas99/simple-nextflow-salmon:0.6.0`; Nextflow and Java stay outside it. Use a shared Apptainer cache and ensure work, output, FASTQ, reference, and cache paths are visible on compute nodes. Set site-specific queue, executor, or resource overrides in a separate launch config (`-c site.config`). Immutable reference entries are never removed by the workflow.
