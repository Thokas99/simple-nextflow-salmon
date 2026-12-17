# Reference preparation and caching

## Reference files

Keep the transcript FASTA, genome FASTA and annotation GTF from the same GENCODE release and assembly. For the defaults (GENCODE 50, GRCh38.p14), place these files in `--reference-dir`:

- `gencode.v50.transcripts.fa.gz`
- `GRCh38.p14.genome.fa.gz`
- `gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz`

`--download` fetches missing files from the official GENCODE distribution and checks them against its `MD5SUMS`. `sns` combines the transcript and genome FASTAs, uses genome sequence names as decoys, and builds the index with `salmon index --gencode`.

## Reuse and rebuild

The index lives in `<cache-dir>/<key>/`, with the index, the decoy list, `annotation.gtf.gz`, `reference_manifest.json` and `salmon_index.log` (Salmon's output; the terminal shows only `sns` messages). If the build fails, the log stays at `<cache-dir>/.<key>.index.log` and the error shows its last lines. The key is a hash of the GENCODE release, GRCh38 patch, Salmon version, k-mer size and index options, and the SHA-256 of the three reference files. A Salmon upgrade or a reference change therefore gives a new key and a new index. SHA-256 values of the reference files are remembered in `<cache-dir>/.sha256-memo.json`, keyed by file size and modification time, so unchanged files are not rehashed.

An entry is built in a temporary directory and moved into place only when it is complete, so an entry is either complete or absent. Reuse requires a matching manifest and every expected index file. An existing entry is never overwritten: if the directory exists but is incomplete or does not match, `sns` stops and names it. Delete that directory to rebuild it.

Keep `reference_manifest.json` with the run record. `sns run` records the cache key in `pipeline_info/run_provenance.json`.
