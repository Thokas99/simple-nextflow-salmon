# Input and samplesheet rules

Use exactly one of `--samplesheet samplesheet.csv` and `--fastq_dir /data/fastqs`. Prefer a samplesheet when you need to review and archive the read-to-sample mapping.

## Samplesheet

Use the exact header `sample,fastq_1,fastq_2` and one row per read pair. In this example, the two lanes produce one Salmon quantification for `sampleA`:

```csv
sample,fastq_1,fastq_2
sampleA,/data/fastqs/sampleA_S1_L001_R1_001.fastq.gz,/data/fastqs/sampleA_S1_L001_R2_001.fastq.gz
sampleA,/data/fastqs/sampleA_S1_L002_R1_001.fastq.gz,/data/fastqs/sampleA_S1_L002_R2_001.fastq.gz
```

Assign distinct IDs to biological replicates. The validator rejects blank fields, unsafe sample IDs, unsupported extensions, unreadable files, identical mates, duplicate rows, reused FASTQs, and basename collisions.

Relative FASTQ paths resolve from the Nextflow launch directory, not the samplesheet directory. With Apptainer, if a FASTQ directory is not already visible to the container, mount it read-only at the same path. Put `apptainer.runOptions = '-B /data/fastqs:/data/fastqs:ro'` in `binds.config` and launch Nextflow with `-c binds.config`.

## Automatic discovery

The generator recursively supports `.fastq`, `.fastq.gz`, `.fq`, and `.fq.gz`:

```bash
python3 scripts/make_samplesheet.py FASTQ_DIR --dry-run
python3 scripts/make_samplesheet.py FASTQ_DIR -o samplesheet.csv
```

Supported forms include simple `<sample>_R1.fastq.gz`, Illumina `<sample>_S1_L001_R1_001.fastq.gz`, and MGI `<run>_L01_<sample>_1.fq.gz`. Set `--fastq_naming` to `illumina`, `mgi`, or `simple` when you know the convention. The default `auto` rejects ambiguous or mixed names.

Before quantification, run `--validate_only true` and review `pipeline_info/resolved_samplesheet.csv` under the chosen output directory.
