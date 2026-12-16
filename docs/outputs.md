# Outputs and downstream analysis

## Review the run

Open `qc/multiqc/multiqc_report.html` to review read QC and quantification metrics. The report combines FastQC-Rust, fasterp, SeqKit, Salmon, and the post-tximport estimated library size and detected-gene metrics. Use them to investigate unusual samples in context. The workflow does not assign pass/fail labels or exclude samples.

FastQC-Rust, SeqKit, and fasterp QC inspect the original reads. Salmon also receives the original reads by default. With `--trim true`, Salmon receives adapter-trimmed pairs; quality, length, and polyG filters remain off.

## Interpret estimates

| File | How to read it |
| --- | --- |
| `salmon/<sample>/quant.sf` | Transcript estimates. `NumReads` is an estimated fragment count that can be fractional; `TPM` expresses relative abundance within the sample; `EffectiveLength` accounts for fragment length. |
| `tximport/salmon_gene_tximport.rds` | Gene-level estimates, abundance, and effective lengths. Keep the RDS for downstream tools that use all three. |
| `summary/sample_count_summary.tsv` | Per-sample count summary. |
| `qc/salmon_metrics.tsv` | Native Salmon metadata plus the number of input FASTQ pairs. It does not recompute mapping rates. |

tximport maps versioned transcript IDs to versioned gene IDs using `countsFromAbundance = "no"`. The TSV matrices expose the same quantities separately. Use the gene ID as the key; `gene_annotation.tsv` records gene symbols and types, and `tx2gene.tsv` records the transcript-to-gene mapping.

For downstream analysis with edgeR, import the RDS rather than the TPM table:

```r
txi <- readRDS("results/tximport/salmon_gene_tximport.rds")
y <- edgeR::DGEListFromTximport(txi)
y <- edgeR::calcNormFactors(y)
```

This example imports and normalizes estimates; it does not define an experimental design or test for differential expression.

## Rerun record

Retain `pipeline_info/resolved_samplesheet.csv`, `run_provenance.json`, `software_versions.tsv`, `execution_trace.tsv`, and the reference-cache manifest. Keep the launch configuration separately. The version report records the configured container, Nextflow, and the tools used in the run. The workflow fails its provenance check if runtime Salmon differs from the version recorded in the cache identity.
