# index command

`sns index` builds the full-decoy Salmon index for a GENCODE release, or reuses a matching one. `sns run` performs the same step first, so a separate `sns index` is only needed to build the index ahead of time, for example on a larger machine.

```bash
sns index --reference-dir reference/GRCh38_GENCODE/raw --download
```

- The defaults are GENCODE 50, GRCh38.p14 and k = 31. Change them with `--gencode-release`, `--genome-patch` and `-k`.
- `--download` fetches missing GENCODE files and checks them against GENCODE's `MD5SUMS`.
- The index is built with `salmon index --gencode`, using the genome sequence names as decoys.
- The result is an immutable cache entry under `--cache-dir` (default `<reference-dir parent>/derived`), keyed by a hash of the release, Salmon version, k-mer size and reference files. See [Reference cache](reference-cache.md).
- The full-human build was given 32 GB of memory in v0.6. The build opens many files; raise the soft limit with `ulimit -n 2048` if `sns doctor` warns about it.

## Full usage

```text
$ sns index --help
Build (or reuse) the immutable full-decoy Salmon index for a GENCODE release

Usage: sns index [OPTIONS]

Options:
      --reference-dir <REFERENCE_DIR>      [default: reference/GRCh38_GENCODE/raw]
      --cache-dir <CACHE_DIR>              Cache root [default: <reference-dir parent>/derived]
      --gencode-release <GENCODE_RELEASE>  [default: 50]
      --genome-patch <GENOME_PATCH>        [default: 14]
  -k, --salmon-k <SALMON_K>                [default: 31]
  -t, --threads <THREADS>                  Threads for Salmon and the QC tools [default: 8]
      --salmon <SALMON>                    Salmon executable [default: salmon]
      --download                           Download missing GENCODE files, verified against MD5SUMS
  -h, --help                               Print help
```
