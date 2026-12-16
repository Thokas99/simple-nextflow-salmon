# Reference preparation and caching

SnS combines transcript and genome FASTAs, uses genome sequence names as decoys, checks duplicate/missing identifiers, and runs `salmon index --gencode`.

The cache key includes pipeline version, GENCODE release, GRCh38 patch, Salmon and SeqKit versions, k-mer, index options, and SHA-256 fingerprints of transcript FASTA, genome FASTA, and GTF. Tasks build in isolated Nextflow work directories. A final task copies a complete set to a temporary sibling and atomically renames it to the fingerprint path. Existing destinations cause a safe failure; no recursive cache deletion occurs.

Reuse requires a valid JSON manifest, `info.json`, and all required Salmon index files. The first run with 0.6.1 builds a new index because the pipeline version is part of the cache key. Existing entries remain untouched. An incomplete entry at the expected key cannot be overwritten: for an explicit rebuild, combine `--refresh_reference true` with an empty `--reference_cache_dir`.
