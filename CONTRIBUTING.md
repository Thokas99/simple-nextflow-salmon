# Contributing

Keep changes within `sns`'s paired-end bulk RNA-seq quantification scope and preserve its scientific defaults unless a change is justified and documented.

1. Branch from `main` and make a focused change.
2. Update tests and user-facing documentation with behavior changes.
3. Run:

   ```bash
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   git diff --check
   ```

   `cargo test` uses stub tools. To run the real tools on the synthetic fixture, build the image (below), put wrappers that call `apptainer exec sns.sif <tool>` in a directory, and run `SNS_REAL_TOOLS=<that directory> cargo test --test real_tools`. Or use `pixi run install-tools` and `SNS_REAL_TOOLS=$PWD/.pixi/envs/default/bin`.

4. Validate the image when you change `apptainer/sns.def`, `envs/salmon-rnaseq.yml` or `scripts/container-stage.sh`: `bash scripts/build_sif.sh sns.sif`, then `apptainer exec sns.sif sns doctor`. The `SIF` workflow can also be run by hand from the Actions tab; it pushes only on a version tag.
5. Open a pull request and describe compatibility and scientific effects.

Do not commit biological data, credentials, absolute local paths, work directories or generated results.

## Documentation

Use Python 3.11 or later to preview the [documentation site](https://thokas99.github.io/simple-nextflow-salmon/):

```bash
python3 -m venv .venv
.venv/bin/python -m pip install -r requirements-docs.txt
.venv/bin/zensical build --clean --strict
.venv/bin/zensical serve
```

GitHub Actions publishes the strict build from `main`. Edit Markdown in `docs/`; do not commit generated `site/` files.
