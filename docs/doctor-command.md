# doctor command

`sns doctor` checks the environment before a run. It prints the version and location of every tool and R package, then the cores, memory (cgroup-aware) and open-file limit it sees, and the container environment when there is one. It exits 1 when a tool is missing.

```bash
sns doctor
```

Tools that are not on `PATH` can be named with `--salmon`, `--fastqc`, `--fasterp`, `--multiqc` and `--rscript`. It warns when memory is below 32 GiB (the full-human index was built with 32 GB in v0.6) and when the open-file limit is low; see [Troubleshooting](troubleshooting.md).

## Full usage

```text
$ sns doctor --help
Show tool versions, cores, memory, file limits and the environment; exit 1 if a tool is missing

Usage: sns doctor [OPTIONS]

Options:
      --salmon <SALMON>    Salmon executable [default: salmon]
      --fastqc <FASTQC>    [default: fastqc]
      --fasterp <FASTERP>  [default: fasterp]
      --multiqc <MULTIQC>  [default: multiqc]
      --rscript <RSCRIPT>  [default: Rscript]
  -h, --help               Print help
```
