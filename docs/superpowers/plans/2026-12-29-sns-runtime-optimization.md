# SNS Runtime Correctness and Performance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix the audited CLI correctness and repeated-work issues without changing scientific results or existing output files.

**Architecture:** Keep `sns`'s current modules and cache bundle layout. Make quant validation and dependency probes stage-aware; derive a separate Salmon-index identity so a GTF-only update can reuse a validated index while retaining a new full-reference cache entry. Keep old cache entries untouched.

**Tech Stack:** Rust 2024, std library, existing `anyhow`, `serde`, `sha2`, Cargo integration tests with stub tools.

**Spec:** `docs/superpowers/specs/2026-12-29-sns-runtime-and-install-design.md`

## Global Constraints

- Add no dependency and keep supported runtime Linux x86-64.
- `sns run`, `sns aggregate`, and `sns slurm` generation retain full samplesheet and FASTQ preflight validation.
- `sns quant --sample` retains whole-sheet parsing and structural checks but preflights only the selected sample's FASTQs.
- Keep existing result files, samplesheet formats, command stdout, and old cache entries.
- Full reference identity continues to include the GTF; Salmon index identity does not.
- A GTF-only update invalidates tximport and downstream steps, not Salmon index or quantification steps.

## Review Focus

- A selected sample with malformed FASTQ content fails; malformed content in another sample does not block its quant task. Test in Task 2.
- A malformed samplesheet row outside the selected sample still fails structural validation. Test in Task 2.
- A GTF-only change creates a new full-reference entry and reuses the old valid Salmon index. Test in Task 3.
- A GTF-only change skips existing Salmon quant steps but reruns tximport and downstream results. Test in Task 3.
- An incomplete existing cache is never overwritten or reused. Preserve and run the existing test in Task 3.

---

### Task 1: Correct doctor probes

**Files:** `src/doctor.rs`; unit tests in `src/doctor.rs`.

**Interfaces:** Keep `tool_version(tool: &Path) -> Result<String>` and `r_package_versions(rscript: &Path, packages: &[&str]) -> Result<BTreeMap<String, Option<String>>>` unchanged.

- [ ] **Step 1: Add a failing test** named `tool_version_rejects_nonzero_exit_with_output`. Use a temporary executable that prints version text and exits nonzero; assert the call returns an error.
- [ ] **Step 2: Run the focused test** with `cargo test --locked tool_version_rejects_nonzero_exit_with_output`; confirm it fails because output currently counts as success.
- [ ] **Step 3: Check the exit status** in `tool_version` before accepting the output; preserve the existing combined stdout/stderr parsing for successful commands.
- [ ] **Step 4: Run the focused doctor test** with `cargo test --locked tool_version_rejects_nonzero_exit_with_output`; confirm pass.
- [ ] **Step 5: Add a failing `inspect` test** named `inspect_queries_r_packages_once`. Use a stub executable that records `-e` calls and returns both package versions; assert exactly one package query.
- [ ] **Step 6: Run the focused test** with `cargo test --locked inspect_queries_r_packages_once`; confirm it fails because `inspect` currently probes each package separately.
- [ ] **Step 7: Batch the package probe** by calling `r_package_versions` once with `R_PACKAGES`, then build the report in the existing package order.
- [ ] **Step 8: Run doctor unit tests** with `cargo test --locked --lib doctor::tests`; confirm pass.

### Task 2: Make quant startup sample- and stage-aware

**Files:** `src/validate.rs`, `src/run.rs`, `tests/validate.rs`, `tests/run.rs`.

**Interfaces:** Keep `validate(path, launch_dir)` and `discover(dir, naming)` full-validation APIs. Add `validate_sample(path, launch_dir, sample)` and `discover_sample(dir, naming, sample)` with the same return type `Result<Sheet>`. Change private `load_sheet` to accept `only: Option<&str>`; `start` passes its selected sample and `samples` passes `None`.

**Produced types:** Keep `Versions { salmon, fastqc, fasterp }`. Add private `AggregateVersions { multiqc, r, r_packages }`; store it as `Option<AggregateVersions>` in `Ctx`, populated for `All` and `Aggregate` only.

- [ ] **Step 1: Add failing validation tests** named `validate_sample_preflights_only_selected_sample` and `validate_sample_still_rejects_structural_errors_elsewhere`. Include one selected malformed FASTQ and one non-selected malformed FASTQ; assert selected content is checked while malformed CSV structure anywhere still fails.
- [ ] **Step 2: Run those tests** with `cargo test --locked --test validate validate_sample`; confirm the new API is missing or behavior is wrong.
- [ ] **Step 3: Share parse/group logic** between full and sample-scoped validation. Filter only the preflight loop; preserve path, duplicate, basename, and CSV checks for all rows. Add the matching `discover_sample` wrapper using the same scoped preflight behavior.
- [ ] **Step 4: Add a failing run test** named `quant_does_not_require_aggregate_only_tools`. Run `quant` with working Salmon/FastQC/fasterp and unavailable MultiQC/Rscript; assert quant succeeds. Assert a run/aggregate path still requires its aggregate tools.
- [ ] **Step 5: Run the focused test** with `cargo test --locked --test run quant_does_not_require_aggregate_only_tools`; confirm it fails because `quant` currently probes aggregate-only dependencies.
- [ ] **Step 6: Pass `only` through `start`**. Probe Salmon, FastQC-Rust, and fasterp for `Quant`; probe MultiQC, Rscript, tximport, and data.table only for `All` and `Aggregate`.
- [ ] **Step 7: Run focused validation and run tests** with `cargo test --locked --test validate` and `cargo test --locked --test run`; confirm pass.

### Task 3: Reuse the Salmon index across annotation-only updates

**Files:** `src/reference.rs`, `src/run.rs`, `src/main.rs`, `tests/reference.rs`, `tests/run.rs`.

**Interfaces:** Keep `Identity::key()` as the full-reference key. Add `Identity::index_key() -> String`, hashing schema, release, genome patch, Salmon version, k, index options, transcript digest, and genome digest, excluding `gtf_sha256`. Add `index_key: String` and `index_reused: bool` to `IndexOutcome`; keep `key` as the full-reference key and `reused` as exact full-cache reuse.

- [ ] **Step 1: Add failing reference and run tests.** `gtf_only_change_reuses_valid_index` changes only GTF contents and asserts a changed full key, unchanged index key, `index_reused == true`, both entries remain complete, and Salmon index was invoked once. `gtf_only_change_skips_salmon_and_reruns_aggregate` changes only GTF after a successful run and asserts Salmon quant is skipped while tximport and downstream steps rerun.
- [ ] **Step 2: Run both focused tests** with `cargo test --locked --test reference gtf_only_change_reuses_valid_index` and `cargo test --locked --test run gtf_only_change_skips_salmon_and_reruns_aggregate`; confirm both fail.
- [ ] **Step 3: Add index-identity comparison and legacy lookup** in `reference.rs`. Search direct cache-entry directories for a complete manifest whose non-GTF identity matches. Never mutate or delete the old entry.
- [ ] **Step 4: Publish the new full-reference entry atomically** from a validated matching index: hard-link index files, decoys, and log into the temp entry when possible; copy when hard links fail; copy the current GTF and write the current full manifest. Fall back to the existing full build when no valid matching index exists.
- [ ] **Step 5: Use `index_key` for Salmon step hashing and node-local scratch names** in `run.rs`; retain the full `key` for tximport invalidation and provenance. Adjust `sns index` status text to distinguish exact cache reuse from index reuse.
- [ ] **Step 6: Run reference and run tests** with `cargo test --locked --test reference` and `cargo test --locked --test run`; confirm pass, including the existing incomplete-entry test.

### Task 4: Remove small repeated work in discovery and summary

**Files:** `src/main.rs`, `src/samplesheet.rs`, `tests/samplesheet.rs`.

**Interfaces:** Keep public `parse_fastq(path, naming)` unchanged. Add a private parser that accepts an already-resolved `PathBuf`; call it from `find_fastqs` with the resolved path already used for sorting.

- [ ] **Step 1: Add a failing CLI assertion** to the existing samplesheet command test: the summary reports the correct biological sample, pair, and technical-lane counts.
- [ ] **Step 2: Run the focused test** with `cargo test --locked --test samplesheet dry_run_quoted_csv_and_no_overwrite`; confirm the new summary assertion fails.
- [ ] **Step 3: Replace the growing-vector search** in `main` with a map keyed by sample; preserve the current stderr text and values.
- [ ] **Step 4: Reuse the canonical path** in `find_fastqs` rather than canonicalizing each candidate again in `parse_fastq`.
- [ ] **Step 5: Run samplesheet tests** with `cargo test --locked --test samplesheet`; confirm pass, including symlink and collision cases.
