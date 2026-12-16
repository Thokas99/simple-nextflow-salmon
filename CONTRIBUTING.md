# Contributing

Keep changes within SnS's paired-end bulk RNA-seq quantification scope and preserve its scientific defaults unless a change is justified and documented.

1. Branch from `main` and make a focused change.
2. Update tests and user-facing documentation with behavior changes.
3. Run:

   ```bash
   python3 -m unittest discover -s tests -p 'test_*.py'
   bash tests/test_validation.sh
   NXF_SYNTAX_PARSER=v2 nextflow lint .
   git diff --check
   ```

4. Validate the container: use the [native Apptainer build and smoke commands](docs/installation.md#dependency-image) locally, or build the OCI image with `docker build -t "ghcr.io/thokas99/simple-nextflow-salmon:$(cat VERSION)" -f Containerfile .` and run the two smoke tests with `SNS_TEST_PROFILE=docker,ci`. CI runs the Docker build and both smoke tests on pull requests.
5. Open a pull request and describe compatibility and scientific effects.

Do not commit biological data, credentials, absolute local paths, work directories, or generated results.

## Documentation

Use Python 3.11 or later to preview the [documentation site](https://thokas99.github.io/simple-nextflow-salmon/):

```bash
python3 -m venv .venv
.venv/bin/python -m pip install -r requirements-docs.txt
.venv/bin/zensical build --clean --strict
.venv/bin/zensical serve
```

GitHub Actions publishes the strict build from `main`. Edit Markdown in `docs/`; do not commit generated `site/` files.
