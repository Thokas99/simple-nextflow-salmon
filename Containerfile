FROM rust:1.100.1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS rust-tools

COPY scripts/container-stage.sh /opt/sns-build/container-stage.sh
RUN sh /opt/sns-build/container-stage.sh rust

FROM condaforge/miniforge3:26.9.4-2@sha256:3a0d9b6b5d8b9059aca9b82ee7660b5f558b71fe764b94dea294549e88287bcf AS runtime

LABEL org.opencontainers.image.source="https://github.com/Thokas99/simple-nextflow-salmon" \
      org.opencontainers.image.version="0.6.1" \
      org.opencontainers.image.description="Scientific dependencies for simple-nextflow-salmon 0.6.1"

COPY scripts/container-stage.sh /opt/sns-build/container-stage.sh
COPY envs/salmon-rnaseq.yml /opt/sns-build/environment.yml
COPY --from=rust-tools /opt/sns-artifacts /opt/sns-artifacts
RUN sh /opt/sns-build/container-stage.sh runtime

ENV PATH="/opt/sns/bin:${PATH}"
