#!/usr/bin/env bash
# Build the Apptainer image from apptainer/sns.def, refusing a recipe whose version label differs from VERSION.
set -euo pipefail

if [[ $# != 1 || $1 != *.sif ]]; then
    echo 'Usage: bash scripts/build_sif.sh OUTPUT.sif' >&2
    exit 2
fi
output=$(realpath -ms -- "$1")
if [[ -e $output || -L $output ]]; then
    printf 'Output already exists: %s\n' "$output" >&2
    exit 1
fi

# %files paths in the recipe are relative to the repository root.
cd -- "$(dirname -- "$0")/.."
def=apptainer/sns.def
version=$(<VERSION)
grep -qxF "    org.opencontainers.image.version $version" "$def" || {
    printf '%s: version label differs from VERSION (%s)\n' "$def" "$version" >&2
    exit 1
}

output_dir=$(dirname -- "$output")
mkdir -p -- "$output_dir"
scratch=$(mktemp -d "$output_dir/.sns-sif.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
# Use the single-user namespace; --force replaces inherited labels on the private image.
APPTAINER_TMPDIR="$scratch" apptainer build --force --ignore-subuid --ignore-fakeroot-command \
    "$scratch/image.sif" "$def"
mv -Tn -- "$scratch/image.sif" "$output"
if [[ -e $scratch/image.sif ]]; then
    printf 'Output already exists: %s\n' "$output" >&2
    exit 1
fi
printf 'Built %s\n' "$output"
