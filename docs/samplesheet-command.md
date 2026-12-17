# samplesheet command

`sns samplesheet` searches a directory recursively for FASTQs and writes a `sample,fastq_1,fastq_2` CSV, so you can review the read-to-sample mapping before a run.

```bash
sns samplesheet FASTQ_DIR --dry-run     # print the rows only
sns samplesheet FASTQ_DIR -o samplesheet.csv
```

- It recognizes `.fastq`, `.fastq.gz`, `.fq` and `.fq.gz`, in simple (`<sample>_R1.fastq.gz`), Illumina and MGI naming. The default `--fastq-naming auto` rejects ambiguous or mixed names.
- Lanes of one sample share a sample ID; `--lanes-as-samples` makes each lane its own sample.
- An existing output file is kept unless you pass `--overwrite`.

`sns run --fastq-dir` uses the same discovery and writes the result to `pipeline_info/samplesheet.normalized.csv`. Naming conventions and validation rules are in [FASTQs and samplesheets](inputs.md).

## Full usage

```text
$ sns samplesheet --help
Create a lane-aware sample,fastq_1,fastq_2 CSV from a FASTQ directory

Usage: sns samplesheet [OPTIONS] <FASTQ_DIR>

Arguments:
  <FASTQ_DIR>  Directory searched recursively for FASTQs

Options:
  -o, --out <OUT>                    [default: samplesheet.csv]
      --fastq-naming <FASTQ_NAMING>  [default: auto] [possible values: auto, illumina, mgi, simple]
      --lanes-as-samples             Treat detected lanes as separate samples
      --dry-run                      Print the CSV without writing it
      --overwrite                    Replace an existing output samplesheet
  -h, --help                         Print help
```
