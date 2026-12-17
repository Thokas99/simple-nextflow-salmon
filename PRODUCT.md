# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Zensical with its standard documentation theme, published on GitHub Pages.

## Users

Researchers and bioinformatics users running paired-end bulk RNA-seq on a laptop, a VM or one cluster node (Slurm support is experimental). The docs help them check inputs, launch a run, and interpret the outputs.

## Capabilities and constraints

`sns` collects read QC, optionally trims adapters, estimates transcript abundance with Salmon, and summarizes estimates at gene level with tximport. It does not test for differential expression. It ships as one static binary; the tools it runs come from an Apptainer image or a pixi environment.

## Evidence on hand

The operational guides live in `docs/`. Synthetic tests cover execution, resume and report generation, not biological quantification accuracy.
