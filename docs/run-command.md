# run command

`sns run` takes paired-end FASTQs to Salmon, tximport and MultiQC results on one machine. It validates the input, builds or reuses the [index](index-command.md), and runs each step, skipping those whose [done marker](resume.md) still matches.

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

## Notes

- Input is validated before any tool runs; a bad samplesheet fails with the list of problems.
- The steps run in this order: the QC tools in parallel (at most `threads / 2` at a time), then one Salmon run per sample with all threads, then the aggregate steps.
- Change detection and `--force` are described in [Resume and provenance](resume.md).

## Full usage

```text
$ sns run --help
Quantify paired-end samples end to end, resuming at the first step whose inputs changed

Usage: sns run [OPTIONS]

Options:
      --samplesheet <SAMPLESHEET>
          CSV with sample,fastq_1,fastq_2 (repeated sample IDs group technical lanes)
      --fastq-dir <FASTQ_DIR>
          Directory searched recursively for paired FASTQs
      --fastq-naming <FASTQ_NAMING>
          [default: auto] [possible values: auto, illumina, mgi, simple]
      --outdir <OUTDIR>
          [default: results]
      --lib-type <LIB_TYPE>
          Salmon library type: A or a paired-end code such as ISR [default: A]
      --trim
          Trim adapters with fasterp and quantify the trimmed reads (default: QC only)
      --force
          Rerun every step, ignoring done markers
      --reference-dir <REFERENCE_DIR>
          [default: reference/GRCh38_GENCODE/raw]
      --cache-dir <CACHE_DIR>
          Cache root [default: <reference-dir parent>/derived]
      --gencode-release <GENCODE_RELEASE>
          [default: 50]
      --genome-patch <GENOME_PATCH>
          [default: 14]
  -k, --salmon-k <SALMON_K>
          [default: 31]
  -t, --threads <THREADS>
          Threads for Salmon and the QC tools [default: 8]
      --salmon <SALMON>
          Salmon executable [default: salmon]
      --download
          Download missing GENCODE files, verified against MD5SUMS
      --fastqc <FASTQC>
          [default: fastqc]
      --fasterp <FASTERP>
          [default: fasterp]
      --multiqc <MULTIQC>
          [default: multiqc]
      --rscript <RSCRIPT>
          [default: Rscript]
  -h, --help
          Print help
```
