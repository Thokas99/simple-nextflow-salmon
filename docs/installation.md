# Installation

`sns` is one binary. It runs Salmon, FastQC-Rust, fasterp, MultiQC and Rscript (with tximport and data.table), which must be on `PATH` or named with `--salmon`, `--fastqc`, `--fasterp`, `--multiqc` and `--rscript`. Two routes provide all of them at pinned versions. Use `sns doctor` to check either.

| Tool | Version |
| --- | --- |
| Salmon | 2.13.0 |
| FastQC-Rust | 1.1.1 |
| fasterp | 0.4.0 |
| MultiQC | 1.35 |
| R, data.table, tximport | 4.6.2, 1.18.6.1, 1.42.0 |

## Apptainer image (recommended)

The image includes `sns` and every tool listed above. Use Apptainer 1.6 or later on Linux x86-64:

```bash
apptainer pull sns.sif oras://ghcr.io/thokas99/sns:0.7.2 &&
apptainer exec sns.sif sns doctor
```

Once `sns doctor` passes, put your paired FASTQs in `fastq/` and run:

```bash
apptainer exec sns.sif sns run --fastq-dir fastq --download --outdir results
```

If the registry is unavailable, build from the repository root. The image is about 700 MB. The build needs network access to conda-forge, bioconda and crates.io.

```bash
bash scripts/build_sif.sh sns.sif
```

Apptainer mounts your home directory, `/tmp` and the current directory. Add `--bind /data` for FASTQs or references anywhere else.

```bash
apptainer exec --bind /data sns.sif sns run --samplesheet samplesheet.csv --outdir results
```

The recipe is [`apptainer/sns.def`](https://github.com/Thokas99/simple-nextflow-salmon/blob/main/apptainer/sns.def). It pins its base images by digest and every tool by exact version, and builds `sns` from the same checkout with `cargo install --locked`.

## pixi

[pixi](https://pixi.sh) installs the locked scientific environment (`pixi.toml`, `pixi.lock`, linux-64):

```bash
pixi install --locked
pixi run install-tools      # tximport 1.42.0, FastQC-Rust, fasterp and sns
pixi run sns doctor
```

Bioconda ships tximport 1.38.2 only, so `install-tools` installs 1.42.0 from the Bioconductor tarball after checking its SHA-256. The Rust tools are compiled in a separate `build` environment (Rust, CMake, a C/C++ compiler) and installed into the default one, so the default environment holds only the scientific pins.

## Resources

The full-human `salmon index` was built with 32 GB of memory in v0.6, and `sns doctor` warns below 32 GiB. Quantification needs far less. To build `sns` yourself, run `cargo build --release`; the scientific tools must still be installed.
