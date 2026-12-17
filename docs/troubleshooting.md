# Troubleshooting

| Message or symptom | Resolution |
| --- | --- |
| `sns doctor` reports a missing tool | Put the tool on `PATH`, name it with `--salmon`, `--fastqc`, `--fasterp`, `--multiqc` or `--rscript`, or run inside the [image or pixi environment](installation.md). |
| `Samplesheet validation failed` | Fix every listed problem; nothing has run yet. |
| `FASTQ pairing failed`, ambiguous names | Use a complete supported naming pattern, or set `--fastq-naming`; do not infer lanes manually. |
| `basename collision` | Make FASTQ basenames globally unique in the samplesheet. |
| `unsafe sample identifier` | Use sample IDs without quotes, control characters, `$`, backticks or shell operators. |
| `cache entry ... exists but is incomplete or does not match` | Entries are immutable. Delete that directory to rebuild it. |
| An index is built when you expected reuse | Compare the key with `reference_manifest.json` in the old entry: a different Salmon version, k-mer size, release or reference file gives a new key. |
| `step '...' failed` | Read the log named in the message, under `<outdir>/.sns/logs/`. Fix the cause and rerun; finished steps are skipped. |
| A step reruns when you expected it to be skipped | A FASTQ, tool version or option changed. Compare with the marker in `<outdir>/.sns/steps/`. |
| A step is skipped after you replaced a FASTQ | Resume compares path, size and modification time. Use `--force`. |
| `cannot aggregate: ... no done marker` | Experimental Slurm path: run `sns quant --sample <sample>` with the same options. |
| `'salmon' failed` during `sns index` | Read the log named in the message: `<cache-dir>/.<key>.index.log`. |
| `sns doctor` warns about memory | The full-human index was built with 32 GB in v0.6. Build it on a larger node. |
| `sns doctor` warns about the open-files limit | The index build opens many bin files; raise the soft limit with `ulimit -n 2048` (simpleaf's recommendation) in the shell or job script that runs `sns index`. |
| Transcript overlap too low | Confirm the quantification reference and the GTF are the same GENCODE release. |
| Non-finite tximport matrix | Inspect malformed or empty `quant.sf` files and the Salmon logs. |
