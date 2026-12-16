# simple-nextflow-salmon

[![CI](https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml/badge.svg)](https://github.com/Thokas99/simple-nextflow-salmon/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/Thokas99/simple-nextflow-salmon?display_name=tag&sort=semver)](https://github.com/Thokas99/simple-nextflow-salmon/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Nextflow](https://img.shields.io/badge/Nextflow-%E2%89%A526.10.8-23aa62)](https://www.nextflow.io/)
[![Apptainer / Docker](https://img.shields.io/badge/runtime-Apptainer%20%2F%20Docker-2496ED)](https://www.nextflow.io/docs/latest/container.html)
[![GHCR image](https://img.shields.io/badge/image-GHCR-2496ED?logo=docker&logoColor=white)](https://github.com/Thokas99/simple-nextflow-salmon/pkgs/container/simple-nextflow-salmon)
[![Citation](https://img.shields.io/badge/citation-CFF-orange)](CITATION.cff)

A Nextflow workflow for paired-end bulk RNA-seq: read QC, optional adapter trimming, Salmon quantification, and gene-level estimates with tximport. It does not test for differential expression.

[Documentation](https://thokas99.github.io/simple-nextflow-salmon/)

```mermaid
flowchart LR
  accTitle: Paired-end RNA-seq workflow
  accDescr: Original reads feed QC. Salmon receives the original reads by default or adapter-trimmed reads when trimming is enabled.
  reads[Paired FASTQs] --> qc[FastQC-Rust and SeqKit]
  reads --> fasterp[fasterp]
  reads -->|Default| quant[Salmon]
  fasterp -->|Trim enabled| quant
  ref[GENCODE reference] --> index[Full-decoy index] --> quant
  quant --> genes[tximport]
  qc --> report[MultiQC]
  fasterp --> report
  quant --> report
  genes --> report
```

## Quick start

Install Java 17+ and Nextflow 26.10.8+ on the host. For a local checkout, build a SIF with Apptainer 1.6+:

```bash
image="$PWD/work/containers/sns-0.6.1.sif"
test -f "$image" || bash scripts/build_sif.sh "$image"

nextflow run . -profile apptainer --container_image "$image" \
  --samplesheet samplesheet.csv --reference_dir reference/GRCh38_GENCODE/raw \
  --outdir results
```

For release `v0.6.1`, use `nextflow run Thokas99/simple-nextflow-salmon -r v0.6.1` and omit `--container_image` to pull the matching image. Use `-profile docker` for Docker or `-profile apptainer,slurm` for Slurm.

| Option | Behavior |
| --- | --- |
| `--samplesheet FILE` or `--fastq_dir DIR` | Choose one. The CSV header is `sample,fastq_1,fastq_2`; repeated sample IDs group technical lanes. |
| `--trim true` | Trim adapters only. By default, fasterp reports QC and Salmon receives the original reads. |
| `--download_reference true` | Fetch missing reference files. The defaults are GENCODE 50 and GRCh38.p14. |
| `--validate_only true` | Check inputs and cache compatibility without running QC or quantification. |
| `-resume` | Reuse completed Nextflow tasks. |

A matching full-decoy index is reused. Changes to reference files, versions, or index settings create a new cache key. Existing entries are not overwritten. See [input rules](docs/inputs.md), [reference caching](docs/reference-cache.md), or `nextflow run . --help`.

## Outputs

| Path under `results/` | Contents |
| --- | --- |
| `qc/multiqc/multiqc_report.html` | Read QC and quantification metrics. The workflow does not assign pass/fail labels. |
| `salmon/<sample>/quant.sf` | Transcript-level TPM, effective lengths, and estimated fragment counts, which can be fractional. |
| `tximport/` | Gene-level matrices and `salmon_gene_tximport.rds`, which retains counts, abundance, and effective lengths. |
| `pipeline_info/` | Resolved samplesheet, exact tool versions, container identifier, run provenance, and execution trace. |

## Development

[Build the image and run the smoke tests](docs/installation.md#dependency-image) with Docker or Apptainer. The tests use synthetic reads to check workflow behavior, not quantification accuracy on biological samples. See [contributing](CONTRIBUTING.md) and the [release procedure](docs/release.md).

Cite the workflow using [`CITATION.cff`](CITATION.cff) and cite the tools used in your analysis.
