#!/bin/sh
set -eu

artifacts=/opt/sns-artifacts
stage=$1
shift

case "$stage" in
rust)
    export CARGO_HOME=/usr/local/cargo RUSTUP_HOME=/usr/local/rustup
    export PATH="$CARGO_HOME/bin:$PATH" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6}
    apt-get "$@" update
    apt-get "$@" install --yes --no-install-recommends cmake=3.25.1-1
    rm -rf /var/lib/apt/lists/*

    sources=$(mktemp -d)
    trap 'rm -rf -- "$sources"' EXIT
    git clone --depth 1 --branch v1.1.1 https://github.com/ewels/FastQC-Rust.git "$sources/fastqc"
    git clone --depth 1 --branch v0.4.0 https://github.com/drbh/fasterp.git "$sources/fasterp"
    cargo install --locked --path "$sources/fastqc" --root "$artifacts"
    cargo install --locked --path "$sources/fasterp" --root "$artifacts"

    mkdir -p "$artifacts/licenses"
    cp "$sources/fastqc/LICENSE" "$artifacts/licenses/FastQC-Rust-LICENSE"
    cp "$sources/fasterp/LICENSE" "$artifacts/licenses/fasterp-LICENSE"
    cp "$sources/fasterp/LICENSE.fastp" "$artifacts/licenses/fastp-LICENSE"
    git -C "$sources/fastqc" archive --format=tar.gz --output="$artifacts/licenses/FastQC-Rust-source.tar.gz" HEAD
    curl --fail --location --silent --show-error \
        https://bioconductor.org/packages/3.24/bioc/src/contrib/tximport_1.42.0.tar.gz \
        --output "$artifacts/tximport_1.42.0.tar.gz"
    ;;
runtime)
    install -d /usr/local/bin /usr/share/licenses/simple-nextflow-salmon
    install -m 755 "$artifacts/bin/fastqc" "$artifacts/bin/fasterp" /usr/local/bin/
    install -m 644 "$artifacts/licenses/"* /usr/share/licenses/simple-nextflow-salmon/

    CONDA_CHANNEL_PRIORITY=strict /opt/conda/bin/conda env create -p /opt/sns -f /opt/sns-build/environment.yml
    /opt/conda/bin/conda clean --all --yes
    printf '%s  %s\n' 5a948f6c6d307459192f2a6ed21c871c72de7d61159f021a910af4ab9423c589 \
        "$artifacts/tximport_1.42.0.tar.gz" | sha256sum --check -
    /opt/sns/bin/R CMD INSTALL "$artifacts/tximport_1.42.0.tar.gz"
    rm -rf -- "$artifacts" /opt/sns-build

    export PATH="/opt/sns/bin:$PATH"
    fastqc --version
    fasterp --version
    seqkit version
    salmon --version
    multiqc --version
    Rscript -e 'stopifnot(as.character(packageVersion("tximport")) == "1.42.0")'
    ;;
*)
    printf 'Unknown container stage: %s\n' "$stage" >&2
    exit 2
    ;;
esac
