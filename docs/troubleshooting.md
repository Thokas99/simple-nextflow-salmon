# Troubleshooting

| Message or symptom | Resolution |
|---|---|
| `ambiguous FASTQ name` | Use a complete supported naming pattern; do not infer lanes manually |
| `basename collision` | Make FASTQ basenames globally unique in the samplesheet |
| `shell-sensitive characters` | Move inputs/outputs to paths without quotes, control characters, `$`, backticks, or shell operators |
| Cache will be built unexpectedly | Compare the expected [cache identity](reference-cache.md#reuse-and-rebuild) with `reference_manifest.json`, including versions, source hashes, and index settings. |
| Existing immutable cache during publication | Check whether a concurrent run published a complete entry. If it validates, retry with `-resume`. If it is incomplete, use a new cache directory. |
| Transcript overlap too low | Confirm the quantification reference and GTF are the same GENCODE release |
| Non-finite tximport matrix | Inspect malformed/empty `quant.sf` files and Salmon logs |
