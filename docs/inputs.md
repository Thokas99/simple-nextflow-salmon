# Input and samplesheet rules

Use exactly one of `--samplesheet samplesheet.csv` and `--fastq-dir /data/fastqs`. Prefer a samplesheet when you need to review and archive the read-to-sample mapping.

## Samplesheet

Use the exact header `sample,fastq_1,fastq_2` and one row per read pair. In this example, the two lanes produce one Salmon quantification for `sampleA`:

```csv
sample,fastq_1,fastq_2
sampleA,/data/fastqs/sampleA_S1_L001_R1_001.fastq.gz,/data/fastqs/sampleA_S1_L001_R2_001.fastq.gz
sampleA,/data/fastqs/sampleA_S1_L002_R1_001.fastq.gz,/data/fastqs/sampleA_S1_L002_R2_001.fastq.gz
```

Repeated sample IDs are technical lanes of one library: FastQC-Rust and fasterp run per pair, and Salmon receives all the lanes of a sample together. Assign distinct IDs to biological replicates.

The validator rejects blank fields, unsafe sample IDs, unsupported extensions, unreadable files, identical mates, duplicate rows, reused FASTQs and basename collisions. It reports every problem at once, before any tool runs.

Relative FASTQ paths resolve from the directory you launch `sns` in, not from the samplesheet's directory. With Apptainer, make sure the FASTQ directory is visible in the container (`--bind /data`).

## Automatic discovery

`sns samplesheet` searches a directory recursively for `.fastq`, `.fastq.gz`, `.fq` and `.fq.gz`:

```bash
sns samplesheet FASTQ_DIR --dry-run
sns samplesheet FASTQ_DIR -o samplesheet.csv
```

`--dry-run` prints the rows without writing, `--overwrite` replaces an existing file, and `--lanes-as-samples` makes each lane its own sample. `sns run --fastq-dir FASTQ_DIR` uses the same discovery and writes the result to `pipeline_info/samplesheet.normalized.csv`.

Supported forms include simple `<sample>_R1.fastq.gz`, Illumina `<sample>_S1_L001_R1_001.fastq.gz` and MGI `<run>_L01_<sample>_1.fq.gz`. Set `--fastq-naming` to `illumina`, `mgi` or `simple` when you know the convention. The default `auto` rejects ambiguous or mixed names.
