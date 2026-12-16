# Release procedure

After `main` is green and the version declarations have been reviewed:

```bash
git switch main
git pull --ff-only origin main
test "$(cat VERSION)" = "0.6.1"
git tag -a v0.6.1 -m "v0.6.1: containerized RNA-seq preprocessing"
git push origin v0.6.1
```

The tag workflow rechecks version declarations, runs unit/validation/stub/real/strict tests, builds the shared scientific image, validates the real workflow inside it, and only then publishes the versioned GHCR image and GitHub Release. Verify the workflow, release assets, and GHCR package before announcing the release. Do not create the tag from a feature branch.
