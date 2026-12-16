#!/usr/bin/env bash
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
cd -- "$(dirname -- "$0")/.."

oci_base() {
    local ref name
    ref=$(awk -v stage="$1" '$1 == "FROM" && $3 == "AS" && $4 == stage {print $2}' Containerfile)
    if [[ ! $ref =~ @sha256:[a-f0-9]{64}$ ]]; then
        printf 'Containerfile must pin the %s base by SHA-256 digest\n' "$1" >&2
        return 1
    fi
    name=${ref%@*}
    printf '%s@%s\n' "${name%:*}" "${ref##*@}"
}
rust_base=$(oci_base rust-tools)
runtime_base=$(oci_base runtime)
version=$(<VERSION)

output_dir=$(dirname -- "$output")
mkdir -p -- "$output_dir"
scratch=$(mktemp -d "$output_dir/.sns-sif.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
cat > "$scratch/sns.def" <<EOF
Bootstrap: docker
From: $rust_base
Stage: rust-tools

%files
    scripts/container-stage.sh /opt/sns-build/container-stage.sh

%post
    sh /opt/sns-build/container-stage.sh rust -o APT::Sandbox::User=root

Bootstrap: docker
From: $runtime_base
Stage: runtime

%files
    scripts/container-stage.sh /opt/sns-build/container-stage.sh
    envs/salmon-rnaseq.yml /opt/sns-build/environment.yml

%files from rust-tools
    /opt/sns-artifacts /opt/sns-artifacts

%post
    sh /opt/sns-build/container-stage.sh runtime

%environment
    export PATH="/opt/sns/bin:\$PATH"

%labels
    org.opencontainers.image.source https://github.com/Thokas99/simple-nextflow-salmon
    org.opencontainers.image.version $version
    org.opencontainers.image.description Scientific dependencies for simple-nextflow-salmon $version
EOF

# Use the single-user namespace; --force replaces inherited labels on the private image.
APPTAINER_TMPDIR="$scratch" apptainer build --force --ignore-subuid --ignore-fakeroot-command \
    "$scratch/image.sif" "$scratch/sns.def"
mv -Tn -- "$scratch/image.sif" "$output"
if [[ -e $scratch/image.sif ]]; then
    printf 'Output already exists: %s\n' "$output" >&2
    exit 1
fi
printf 'Built %s\n' "$output"
