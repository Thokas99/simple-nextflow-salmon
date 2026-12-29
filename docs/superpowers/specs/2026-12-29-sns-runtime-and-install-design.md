# SNS runtime and installation improvements

## Intent

Make `sns` easier to install and understand while fixing the concrete correctness and performance issues found in the repository audit. Keep Apptainer as the recommended route. Give users live, concise progress without changing machine-readable stdout or streaming noisy tool logs.

## Goals

- Make `sns doctor` reject failed `--version` commands and check both R packages in one Rscript process.
- Make `sns quant --sample` preflight only that sample's FASTQs while retaining whole-sheet syntax and structural validation. `sns run`, `sns aggregate`, and `sns slurm` generation keep full preflight validation.
- In `quant`, probe only Salmon, FastQC-Rust, and fasterp. `run` and `aggregate` continue checking MultiQC, Rscript, tximport, and data.table.
- Separate Salmon-index inputs from the GTF input. An annotation-only change must update tximport and downstream results without rebuilding the Salmon index or rerunning Salmon quantification.
- Reuse an existing valid index for a GTF-only change. Keep old cache entries immutable and readable; create the new reference entry atomically, reuse index files with hard links when possible, and fall back to copying when hard links are unsupported. Rebuild normally when no matching valid index exists. Preserve both index and full-reference identities in provenance.
- Move the SIF tag/version check ahead of Apptainer setup and the image build on tag pushes. Manual workflow runs still build and smoke-test without publishing.
- Replace quadratic sample-summary counting with a map and reuse canonical FASTQ paths during discovery.
- Print per-step `Running`, `Skipped`, `Finished`, or `Failed` events to stderr. Keep tool output in `.sns/logs`; stdout remains unchanged. Print the long Salmon-index build start before invoking Salmon. Keep the final report as counts and the result path rather than repeating every step.
- Put the published Apptainer pull/check/run path first in Installation and Quick start. Keep pixi and build-from-checkout instructions as alternatives; add no installer or dependency.
- Commit the verified work and prepare a pull request.

## Non-goals

- No changes to scientific calculations, tool versions, result file formats, or default reference.
- No new install mechanism, dependency, `--verbose` flag, or raw tool-output streaming.
- No deletion of existing reference caches or other user data.
- No percentages or ETA estimates; step completion is the reliable progress signal available without estimating external-tool work.

## Approaches considered

1. **Chosen:** Fix the audited paths directly; emit concise step events on stderr; retain the published Apptainer image as the default and reorder the existing docs. This solves the identified problems without adding a second install path or a new CLI option.
2. Stream every tool's output or add an opt-in verbose mode. Rejected: the user chose step events, and raw tool output is noisy and would complicate log and stdout behavior.
3. Add an installer script or replace pixi. Rejected: the image already bundles the runtime tools; another installer adds maintenance and pixi remains a supported alternative.

## Design details

### Runtime and validation

Keep full samplesheet parsing and structural checks for every command. Pass the selected sample into validation for `quant` so only its FASTQ pairs receive file preflight. Keep `sns slurm` generation's full preflight, and keep full preflight for `run` and `aggregate`.

Use stage-specific tool probes. The quant stage needs versions for Salmon, FastQC-Rust, and fasterp only. The all-in-one and aggregate stages also need MultiQC, Rscript, tximport, and data.table. `doctor` treats a nonzero version-command exit as a failure and obtains both R package versions in one call.

### Reference cache

Retain the existing full-reference key and manifest shape for compatibility. Derive an additional index key from the release/assembly, Salmon version, k-mer size, index options, transcript FASTA digest, and genome FASTA digest; exclude the GTF digest. For a changed GTF, find a complete existing cache with the same index identity, create a new immutable full-reference cache entry using its validated index and decoys, and store the new GTF and manifest there. The Salmon step hash and node-local scratch name use the index key; tximport and provenance retain the full-reference/GTF identity. Existing entries remain untouched, and normal index building remains the fallback.

### Progress and installation

Emit one complete status line per step to stderr, including verify-only aggregate checks. Tool stdout/stderr stays in the existing log files. The published image remains the first installation path: pull it, run `sns doctor`, then run `sns` through `apptainer exec`. Show the Apptainer prefix on the Quick start command; place pixi and local image builds after the default path.

## Verification

Add focused tests for nonzero version exits, sample-scoped preflight, quant's stage-specific dependencies, GTF-only cache reuse and downstream invalidation, and live step events. Run the existing tests for changed modules and callers, formatting and clippy checks, and the same strict Zensical build used by CI. Inspect the generated docs and CLI help blocks for consistent commands. Before commit, run GitNexus change detection; commit only this work using the session commit tool, then prepare the PR with the verified diff and checks.
