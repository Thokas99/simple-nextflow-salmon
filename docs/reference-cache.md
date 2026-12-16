# Reference preparation and caching

## Reference files

Keep the transcript FASTA, genome FASTA, and annotation GTF from the same GENCODE release and assembly. For the defaults (GENCODE 50, GRCh38.p14), place these files in `--reference_dir`:

- `gencode.v50.transcripts.fa.gz`
- `GRCh38.p14.genome.fa.gz`
- `gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz`

`--download_reference true` fetches missing files from the official GENCODE distribution and checks them against its `MD5SUMS`. The workflow combines the transcript and genome FASTAs, uses genome sequence names as decoys, and builds the index with `salmon index --gencode`.

## Reuse and rebuild

The cache key includes the pipeline, GENCODE, GRCh38 patch, Salmon, and SeqKit versions; k-mer and index options; and SHA-256 hashes of the three reference files. A version bump or reference change can require a new index. Completed entries are published atomically and never overwritten.

Reuse requires a matching `reference_manifest.json`, readable `salmon_index/info.json`, and all required index files. Keep the manifest with the run record. To rebuild without touching an existing entry, use `--refresh_reference true` and point `--reference_cache_dir` at a new, empty directory.
