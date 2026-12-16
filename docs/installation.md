# Installation

Install Java 17+, Nextflow `>=26.10.8`, and a container runtime. Apptainer is recommended for local and HPC use; Docker is also supported. Java and Nextflow stay on the host.

## Apptainer (recommended)

```bash
NXF_ANSI_LOG=0 nextflow run Thokas99/simple-nextflow-salmon \
  -r v0.6.1 -profile apptainer \
  --fastq_dir /data/fastqs --reference_dir /data/reference/raw --outdir results
```

Nextflow pulls the `ghcr.io/thokas99/simple-nextflow-salmon:0.6.1` OCI image and caches it through Apptainer. For an unreleased checkout, [build a local SIF](#dependency-image).

## Docker

```bash
NXF_ANSI_LOG=0 nextflow run Thokas99/simple-nextflow-salmon \
  -r v0.6.1 -profile docker \
  --fastq_dir /data/fastqs --reference_dir /data/reference/raw --outdir results
```

Docker uses the same image and tag.

## Slurm

Install Nextflow and Apptainer on the launch host and use a shared Apptainer cache visible to compute nodes:

```bash
NXF_ANSI_LOG=0 nextflow run . -profile apptainer,slurm \
  --samplesheet samplesheet.csv --reference_dir /data/reference/raw --outdir results
```

## Dependency image

Docker and native Apptainer builds use the base image digests from [`Containerfile`](https://github.com/Thokas99/simple-nextflow-salmon/blob/main/Containerfile), the same build steps, and the same pinned scientific dependencies. `envs/salmon-rnaseq.yml` is a build input, not a runtime Conda profile. GitHub Actions builds and tests the Docker image before publishing it.

From the checkout, build a local image with Apptainer 1.6 or later. If you already have the SIF at the path shown, skip the build command. To rebuild, set `image` to a new path first:

```bash
image="$PWD/work/containers/sns-0.6.1.sif"
bash scripts/build_sif.sh "$image"
SNS_TEST_PROFILE=apptainer,ci SNS_TEST_IMAGE="$image" bash tests/test_stub_workflow.sh
SNS_TEST_PROFILE=apptainer,ci SNS_TEST_IMAGE="$image" bash tests/test_real_workflow.sh
nextflow run . -profile apptainer --container_image "$image" \
  --samplesheet samplesheet.csv --reference_dir /data/reference/raw
```

The builder refuses to replace an existing image. Use a new path when rebuilding.
