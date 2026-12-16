# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Zensical with its standard documentation theme, published on GitHub Pages.

## Users

Researchers and bioinformatics users running paired-end bulk RNA-seq locally or on Slurm. The docs help them check inputs, launch a run, and interpret the outputs.

## Capabilities and constraints

The workflow collects read QC, optionally trims adapters, estimates transcript abundance with Salmon, and summarizes estimates at gene level with tximport. It does not test for differential expression. Java and Nextflow run on the host; Apptainer is recommended and Docker is supported.

## Evidence on hand

The operational guides live in `docs/`. Synthetic workflow tests cover execution and report generation, not biological quantification accuracy.
