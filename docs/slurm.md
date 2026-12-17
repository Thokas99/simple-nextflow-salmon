# Slurm (experimental)

!!! warning "Experimental"
    `sns slurm` has not been run on a real cluster, only against a stub `sbatch`. The single-node `sns run` is the supported path, and it works on one cluster node inside an `srun` or `sbatch` job. Read the known gaps below before relying on this.

`sns slurm` splits a run into three jobs and writes the scripts; it never submits anything itself.

```bash
sns slurm --samplesheet samplesheet.csv --reference-dir reference/GRCh38_GENCODE/raw \
  --outdir results --slurm-dir slurm --sif /path/to/sns.sif --partition batch
bash slurm/submit.sh
```

It accepts the options of `sns run`, plus `--slurm-dir`, `--sif`, `--partition`, `--account` and the memory and time options below. It prints the path of `submit.sh`, which submits the jobs with `sbatch --parsable` and chains them with `--dependency=afterok:`.

| Script | What it runs |
| --- | --- |
| `index.sbatch` | `sns index`: one high-memory job that builds the Salmon index. |
| `quant.sbatch` | An array with one task per sample, each `sns quant --sample <sample>`: FastQC-Rust, fasterp and Salmon. It uses the finished index and never builds or downloads one. |
| `aggregate.sbatch` | `sns aggregate`: tximport, summaries, metrics, MultiQC and provenance. |

`samples.txt` maps array task numbers to samples. Without `--sif`, `sns` and the tools must be on `PATH` in the job; with it, the scripts call `apptainer exec <sif> sns`. The jobs start in the directory you launched `sns slurm` from, because relative FASTQ paths resolve from there.

`sns aggregate` never reruns a per-sample step. It checks that every sample has a done marker that matches the current options, and otherwise fails and names the step, for example `salmon/S2`. Run `sns quant --sample S2` with the same options to fix it. Because the three commands share the step hashes, a plain `sns run` after the array and the aggregation skips every step.

When `$LOCALSCRATCH` is set in a quantification task, the index is copied there first and Salmon reads the copy.

## Defaults

| Option | Default |
| --- | --- |
| `--index-mem`, `--index-time` | 64G, 24:00:00 |
| `--quant-mem`, `--quant-time` | 32G, 12:00:00 |
| `--aggregate-mem`, `--aggregate-time` | 16G, 04:00:00 |

## Known gaps

- It has not been tested on a real cluster.
- `$LOCALSCRATCH` is not verified under Apptainer. The script adds it to `APPTAINER_BIND`, but that has never been run inside Apptainer.
- `#SBATCH` paths (`--slurm-dir`, `--outdir`) must not contain spaces. How `sbatch` parses quoted paths was not checked.
- The memory and time defaults are not measured.
- `quant` and `aggregate` accept `--download` and ignore it; they never download.
