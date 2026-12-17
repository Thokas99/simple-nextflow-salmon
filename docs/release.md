# Release procedure

Before tagging, review that `VERSION`, `Cargo.toml`, `CITATION.cff` and the `org.opencontainers.image.version` label in `apptainer/sns.def` agree, and that `CHANGELOG.md` has a section for the version.

Run the `SIF` workflow by hand from the Actions tab on the release commit. It builds the image from `apptainer/sns.def` and runs `sns doctor` in it; it pushes nothing, because a manual run is not a tag.

After `main` is green:

```bash
git switch main
git pull --ff-only origin main
test "$(cat VERSION)" = "0.7.0"
git tag -a v0.7.0 -m "v0.7.0: sns, a Rust command-line tool"
git push origin v0.7.0
```

The tag starts two workflows. `Release` rechecks the version declarations, runs `cargo fmt --check`, clippy and the tests, and creates the GitHub Release from the changelog section. `SIF` builds the image, runs `sns doctor` in it, and pushes it to `ghcr.io/thokas99/sns:<version>` only when the tag is `v<VERSION>`. Verify both runs, the release notes and the GHCR package before announcing. Do not create the tag from a feature branch.
