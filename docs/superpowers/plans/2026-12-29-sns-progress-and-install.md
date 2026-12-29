# SNS Progress and Installation UX Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show what `sns` is doing while it runs and make the Apptainer install path obvious.

**Architecture:** Emit concise step events through stderr while keeping tool logs and stdout stable. Move the existing tag/version guard ahead of the SIF build, then reorganize the installation pages around the already-supported Apptainer image.

**Tech Stack:** Rust 2024 CLI, GitHub Actions YAML, Zensical Markdown documentation.

**Spec:** `docs/superpowers/specs/2026-12-29-sns-runtime-and-install-design.md`

## Global Constraints

- Progress uses stderr; stdout remains unchanged for paths and other command results.
- Tool stdout/stderr remains in `.sns/logs`; do not stream raw tool output.
- No new CLI flag, dependency, install script, or package version change.
- Keep Apptainer as the recommended path and retain Pixi and build-from-checkout alternatives.
- A manual SIF workflow run still builds and smoke-tests but does not publish.
- The final PR includes the runtime plan's changes and this plan's changes in one reviewed branch.

## Review Focus

- A failed step prints `Failed: <step>` and retains its existing error/log-tail behavior. Test in Task 1.
- A cached step prints `Skipped: <step>`; a new step prints start and finish events. Test in Task 1.
- Aggregate verify-only steps distinguish checking, verified, and missing states without running tools. Test in Task 1.
- A version-mismatched tag fails before image build; manual dispatch still builds without publishing. Review in Task 2.
- The Apptainer path works from the page as pull → doctor → run, with Pixi commands still complete. Check via strict docs build and Task 2 content review.

---

### Task 1: Add live per-step progress

**Files:** `src/run.rs`, `src/reference.rs`, `src/main.rs`, `tests/run.rs`, `tests/reference.rs`.

**Interfaces:** Keep `run`, `quant`, `aggregate`, and `StepReport` signatures unchanged. Emit complete one-line status events to stderr.

- [ ] **Step 1: Add failing assertions** to `runs_every_step_then_skips_everything_on_rerun` for `Running: <step>`, `Finished: <step>`, and `Skipped: <step>`; assert `run` stdout stays empty. Add assertions to `a_failed_step_leaves_nothing_behind_and_the_next_run_resumes_there` for `Failed: <step>`, to `quant_per_sample_then_aggregate_matches_run_and_run_skips_everything` for verify-only states, and to the reference CLI test for the index-build start message.
- [ ] **Step 2: Run the focused tests** with `cargo test --locked --test run runs_every_step_then_skips_everything_on_rerun`, `cargo test --locked --test run a_failed_step_leaves_nothing_behind_and_the_next_run_resumes_there`, `cargo test --locked --test run quant_per_sample_then_aggregate_matches_run_and_run_skips_everything`, and `cargo test --locked --test reference cli_builds_from_the_repository_fixtures_then_reuses`; confirm the new assertions fail.
- [ ] **Step 3: Emit `Running`, `Finished`, and `Failed` events** in `Engine::step`; emit `Skipped` for a normal cache hit. Print one line per event so concurrent lane work cannot splice messages.
- [ ] **Step 4: Emit verify-only states** as `Checking: <step>`, then `Verified: <step>` or `Missing: <step>`; keep the existing aggregate missing-marker error unchanged.
- [ ] **Step 5: Print the reference build/reuse state before long index work** in `reference::index`. Keep Salmon output captured in the current log file.
- [ ] **Step 6: Remove the duplicate end-of-run step listing** from `main::report`; keep ran/skipped totals and the results path. Update the `steps()` helper in `tests/run.rs` to read `Finished` and `Skipped` events and preserve all current step-count assertions.
- [ ] **Step 7: Run run and reference tests** with `cargo test --locked --test run` and `cargo test --locked --test reference`; confirm pass.

### Task 2: Simplify installation and move the SIF guard earlier

**Files:** `.github/workflows/sif.yml`, `docs/installation.md`, `docs/quickstart.md`.

- [ ] **Step 1: Move the tag/version assertion** to run after checkout and before Apptainer setup or image build, guarded to tag pushes. Leave `workflow_dispatch` behavior unchanged.
- [ ] **Step 2: Reorder Installation** so the published image path appears first with complete pull, doctor, and run commands. Move Pixi and local SIF build instructions below it; retain versions, checksum details, and external bind guidance where needed.
- [ ] **Step 3: Reorder Quick start** so its first runnable command includes `apptainer exec sns.sif` and runs the pipeline with `--download`; label explicit `sns index` as optional.
- [ ] **Step 4: Build docs with the CI command** `zensical build --clean --strict`; confirm links and pages build. Review the SIF workflow diff to confirm the version check precedes image setup/build and manual dispatch still skips publishing.

### Task 3: Verify, commit, and prepare the PR

**Files:** All files from both implementation plans.

- [ ] **Step 1: Run final focused checks**: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked --lib doctor::tests`, `cargo test --locked --test validate`, `cargo test --locked --test run`, `cargo test --locked --test reference`, `cargo test --locked --test samplesheet`, and `zensical build --clean --strict`.
- [ ] **Step 2: Run GitNexus change detection** with `node .gitnexus/run.cjs detect-changes --scope all --repo .`; require a complete, non-truncated result and resolve any affected-flow risks before committing.
- [ ] **Step 3: Commit only this task’s files** using the session `commit` namespace. Do not use `git add` or `git commit`.
- [ ] **Step 4: Push the feature branch and create the PR** with the verified changes, test results, and a concise summary. If GitHub access is unavailable, leave the commit intact and provide the prepared PR title/body.
