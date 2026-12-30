# samplesheet command

`sns samplesheet` creates a lane-aware CSV from a FASTQ directory. Review or edit it, then validate the CSV with `--check` before using it as pipeline input.

```bash
sns samplesheet FASTQ_DIR --dry-run          # print generated CSV only
sns samplesheet FASTQ_DIR -o samplesheet.csv # write generated CSV
sns samplesheet samplesheet.csv --check      # validate edited CSV
```

Check mode uses the existing samplesheet validator, prints the validated sample and FASTQ-pair counts, and suggests the `sns run --samplesheet ...` command. It does not write or prompt. Do not combine `--check` with generation options.

Generation recognizes `.fastq`, `.fastq.gz`, `.fq` and `.fq.gz`, in simple (`<sample>_R1.fastq.gz`), Illumina and MGI naming. The default `--fastq-naming auto` rejects ambiguous or mixed names. Lanes of one sample share a sample ID; `--lanes-as-samples` makes each lane its own sample. An existing output file is kept unless `--overwrite` is passed.

`sns run --fastq-dir` uses the same discovery and writes the result to `pipeline_info/samplesheet.normalized.csv`. Naming conventions and validation rules are in [FASTQs and samplesheets](inputs.md).

## Full usage

```text
$ sns samplesheet --help
Create a lane-aware samplesheet from FASTQs, or validate an edited samplesheet

Usage: sns samplesheet [OPTIONS] <FASTQ_DIR>

Arguments:
  <FASTQ_DIR>  FASTQ directory to scan, or CSV samplesheet when --check is set

Options:
  -o, --out <OUT>                    [default: samplesheet.csv]
      --fastq-naming <FASTQ_NAMING>  [default: auto] [possible values: auto, illumina, mgi, simple]
      --lanes-as-samples             Treat detected lanes as separate samples
      --dry-run                      Print the CSV without writing it
      --overwrite                    Replace an existing output samplesheet
      --check                        Validate an existing samplesheet CSV instead of generating one
  -h, --help                         Print help
```
