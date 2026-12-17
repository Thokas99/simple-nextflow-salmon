# Running sns

## Check the environment

```bash
sns doctor
```

It prints the version and location of every tool and R package, then the cores, memory and open-file limit it sees. It exits 1 when a tool is missing.

## Build the index

```bash
sns index --reference-dir reference/GRCh38_GENCODE/raw --download
```

This builds a full-decoy Salmon index (`salmon index --gencode`) in an immutable, content-addressed cache entry, or reuses a matching one. See [Reference cache](reference-cache.md). `sns run` does the same step first, so a separate `sns index` is only needed to build it ahead of time, for example on a larger machine.

## Quantify

```bash
sns run --samplesheet samplesheet.csv --reference-dir reference/GRCh38_GENCODE/raw --outdir results
```

| Option | Behavior |
| --- | --- |
| `--samplesheet FILE` or `--fastq-dir DIR` | Exactly one of the two. See [FASTQs and samplesheets](inputs.md). |
| `--fastq-naming` | `auto` (default), `illumina`, `mgi` or `simple`, for `--fastq-dir`. |
| `--outdir DIR` | Output directory. Default `results`. |
| `--lib-type CODE` | Salmon library type: `A` (default, automatic) or a paired-end code such as `ISR`. |
| `--trim` | Give Salmon adapter-trimmed reads. Fasterp otherwise only reports; quality, length and polyG filters stay off. FastQC-Rust always inspects the original reads. |
| `--force` | Rerun every step, ignoring done markers. |
| `--reference-dir`, `--cache-dir` | Where the GENCODE files are and where the index is cached (default `<reference-dir parent>/derived`). |
| `--gencode-release`, `--genome-patch`, `-k` | Reference release (50), patch (14) and Salmon k-mer size (31). |
| `-t, --threads` | Threads for Salmon and the QC tools (8). |
| `--download` | Download missing GENCODE files. |
| `--salmon`, `--fastqc`, `--fasterp`, `--multiqc`, `--rscript` | Tool executables, if not on `PATH`. |

Input is validated before any tool runs; a bad samplesheet fails with the list of problems.

## Resume

Each step (FastQC and fasterp per read pair, Salmon per sample, tximport, summary, metrics, MultiQC) writes its results to a temporary directory, moves it into place, and then writes a done marker in `<outdir>/.sns/steps/`. The marker holds a hash of everything the step depends on:

- the tool versions (and the R package versions for R steps), and the step's parameters;
- the input FASTQs, each identified by path, size and modification time;
- for Salmon, the reference cache key, library type and trimming;
- for downstream steps, the hashes of the steps they read.

A step is skipped when its output directory exists and its marker matches. Changing `--lib-type` reruns Salmon and everything after it but not the QC; touching one FASTQ reruns only what depends on it. Threads are not part of any hash. If a step fails, the others that already finished are kept, and the error names the step and its log under `<outdir>/.sns/logs/`. `--force` ignores the markers.

The change detection uses file size and modification time, not file contents. Replacing a FASTQ with different content of the same size and timestamp is not noticed; use `--force` then.

The steps run in this order: the QC tools in parallel (at most `threads / 2` at a time), then one Salmon run per sample with all threads, then the aggregate steps.
