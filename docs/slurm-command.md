# slurm command (experimental)

!!! warning "Experimental"
    `sns slurm` has not been run on a real cluster, only against a stub `sbatch`. The single-node `sns run` is the supported path, and it works on one cluster node inside an `srun` or `sbatch` job. Read the known gaps below before relying on this.

`sns slurm` splits a run into three jobs and writes the scripts; it never submits anything itself.

```bash
submit=$(sns slurm --samplesheet samplesheet.csv --reference-dir reference/GRCh38_GENCODE/raw \
  --outdir results --slurm-dir slurm --sif /path/to/sns.sif --partition batch)
bash "$submit"
```

It accepts the options of `sns run`, plus `--slurm-dir`, `--sif`, `--partition`, `--account` and the memory and time options below. Each invocation writes an independent generation under `--slurm-dir/generations/`; it prints that generation's `submit.sh`, which submits the jobs with `sbatch --parsable` and chains them with `--dependency=afterok:`. Existing generations are left untouched.

| Script | What it runs |
| --- | --- |
| `index.sbatch` | `sns index`: one high-memory job that builds the Salmon index. |
| `quant.sbatch` | An array with one task per sample, each `sns quant --sample <sample>`: FastQC-Rust, fasterp and Salmon. It uses the finished index and never builds or downloads one. |
| `aggregate.sbatch` | `sns aggregate`: tximport, summaries, metrics, MultiQC and provenance. |

Each generation contains `samplesheet.csv` (the full normalized samplesheet with absolute FASTQ paths), `samples/<sample>.csv` (one normalized CSV per sample), and `samples.txt` (the array-task roster). Quant jobs read only their per-sample CSV; aggregation reads the full snapshot. Later changes to the source samplesheet or later generations do not change these files. The jobs still validate their FASTQ inputs when they run. Without `--sif`, `sns` and the tools must be on `PATH` in the job; with it, the scripts call `apptainer exec <sif> sns`. The jobs start in the directory you launched `sns slurm` from.

`sns aggregate` never reruns a per-sample step. It checks that every sample has a done marker that matches the current options, and otherwise fails and names the step, for example `salmon/S2`. Run `sns quant --sample S2` with the same options to fix it. Because the three commands share the step hashes, a plain `sns run` after the array and the aggregation skips every step.

When `$LOCALSCRATCH` is set in a quantification task, the index is copied there first and Salmon reads the copy.

## Defaults

| Option | Default |
| --- | --- |
| `--index-mem`, `--index-time` | 64G, 24:00:00 |
| `--quant-mem`, `--quant-time` | 32G, 12:00:00 |
| `--aggregate-mem`, `--aggregate-time` | 16G, 04:00:00 |

## Known gaps

- It has not been tested on a real cluster; in particular, Slurm's handling of quoted `#SBATCH` paths with spaces is not verified.
- `$LOCALSCRATCH` is not verified under Apptainer. The script adds it to `APPTAINER_BIND`, but that has never been run inside Apptainer.
- The memory and time defaults are not measured.
- `quant` and `aggregate` accept `--download` and ignore it; they never download.

## Full usage

```text
$ sns slurm --help
Write sbatch scripts: index job, quantification array, aggregation (submit with the printed submit.sh)

Usage: sns slurm [OPTIONS]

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
      --slurm-dir <SLURM_DIR>
          Where the scripts, the sample list and the job logs go [default: slurm]
      --sif <SIF>
          Run the tools as `apptainer exec <SIF> ...` (default: `sns` and the tools are on PATH)
      --partition <PARTITION>

      --account <ACCOUNT>

      --index-mem <INDEX_MEM>
          Memory of the index job (the full human index was built with 32 GB in v0.6) [default: 64G]
      --index-time <INDEX_TIME>
          [default: 24:00:00]
      --quant-mem <QUANT_MEM>
          Memory of each quantification task [default: 32G]
      --quant-time <QUANT_TIME>
          [default: 12:00:00]
      --aggregate-mem <AGGREGATE_MEM>
          [default: 16G]
      --aggregate-time <AGGREGATE_TIME>
          [default: 04:00:00]
  -h, --help
          Print help
```

```text
$ sns quant --help
FastQC, fasterp and Salmon for one sample, against an index built by `sns index` (a Slurm array task)

Usage: sns quant [OPTIONS] --sample <SAMPLE>

Options:
      --sample <SAMPLE>
          Sample ID, as in the samplesheet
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

```text
$ sns aggregate --help
tximport, summaries, metrics, MultiQC and provenance, once every sample has been through `sns quant`

Usage: sns aggregate [OPTIONS]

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
