# Outputs and downstream analysis

## Layout

```text
results/
  qc/fastqc/<sample>_<R1 stem>/    FastQC-Rust, one directory per read pair
  qc/fasterp/<sample>_<R1 stem>/   fasterp JSON and HTML, one per read pair
  qc/metrics/                      salmon_metrics.tsv, pipeline_rna_qc_mqc.json
  qc/multiqc/                      multiqc_report.html and multiqc_data/
  salmon/<sample>/                 quant.sf, aux_info/, logs/
  tximport/                        gene-level matrices and salmon_gene_tximport.rds
  summary/                         sample, gene and estimated-count summaries
  pipeline_info/                   samplesheet.normalized.csv, software_versions.tsv, run_provenance.json
  .sns/                            done markers, tool logs, private scripts (not results)
```

## Review the run

Open `qc/multiqc/multiqc_report.html`. It combines FastQC-Rust, fasterp, Salmon and the post-tximport estimated library size and detected-gene metrics. Use them to investigate unusual samples in context; `sns` does not assign pass/fail labels.

FastQC-Rust and fasterp inspect the original reads. Salmon also receives the original reads by default. With `--trim`, Salmon receives adapter-trimmed pairs; quality, length and polyG filters remain off.

## Interpret estimates

| File | How to read it |
| --- | --- |
| `salmon/<sample>/quant.sf` | Transcript estimates. `NumReads` is an estimated fragment count that can be fractional; `TPM` is relative abundance within the sample; `EffectiveLength` accounts for fragment length. |
| `tximport/salmon_gene_tximport.rds` | Gene-level counts, abundance and effective lengths. Keep the RDS for downstream tools that use all three. |
| `summary/sample_count_summary.tsv` | Per-sample count summary. |
| `qc/metrics/salmon_metrics.tsv` | Native Salmon metadata plus the number of input FASTQ pairs. It does not recompute mapping rates. |

tximport maps versioned transcript IDs to versioned gene IDs with `countsFromAbundance = "no"`. The TSV matrices expose the same quantities separately. Use the gene ID as the key; `gene_annotation.tsv` records gene symbols and types, and `tx2gene.tsv` the transcript-to-gene map.

For downstream analysis with edgeR, import the RDS rather than the TPM table:

```r
txi <- readRDS("results/tximport/salmon_gene_tximport.rds")
y <- edgeR::DGEListFromTximport(txi)
y <- edgeR::calcNormFactors(y)
```

This example imports and normalizes estimates; it does not define an experimental design or test for differential expression.

## Provenance

`pipeline_info/run_provenance.json` records the command line, working directory, completion time, `sns` version, parameters, the SHA-256 of the normalized samplesheet, the number of biological samples and read pairs, the version of every tool and R package, the reference cache key and identity, the relevant environment (including the container image when there is one), which steps ran or were skipped, and the SHA-256 of the result files (`quant.sf`, Salmon metadata, summaries and metrics). `software_versions.tsv` lists the tools and their paths.

Retain these two files, `samplesheet.normalized.csv` and the reference `reference_manifest.json` with the results. The provenance describes the last invocation: a run that skipped everything still records the hashes of the files it found. The provenance records hashes, not the FASTQ contents.
