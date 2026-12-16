# Reference preparation and caching

SnS combines transcript and genome FASTAs, uses genome sequence names as decoys, checks duplicate/missing identifiers, and runs `salmon index --gencode`.

The cache key includes pipeline version, GENCODE release, GRCh38 patch, Salmon and SeqKit versions, k-mer, index options, and SHA-256 fingerprints of transcript FASTA, genome FASTA, and GTF. Tasks build in isolated Nextflow work directories. A final task copies a complete set to a temporary sibling and atomically renames it to the fingerprint path. Existing destinations cause a safe failure; no recursive cache deletion occurs.

Reuse requires a valid JSON manifest, `info.json`, and all required Salmon index files. Malformed or incompatible entries are ignored and a distinct fingerprint is built. Version 0.6.0 uses Salmon 2.13.0 and SeqKit 2.14.0, so its cache identity differs from older versions and the first run builds a new index. Existing entries remain untouched. For an explicit rebuild, combine `--refresh_reference true` with an empty `--reference_cache_dir`; SnS refuses to overwrite an existing matching entry.
