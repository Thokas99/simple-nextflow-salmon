# Resume and provenance

Each step (FastQC and fasterp per read pair, Salmon per sample, tximport, summary, metrics, MultiQC) writes its results to a temporary directory, moves it into place, and then writes a done marker in `<outdir>/.sns/steps/`. The marker holds a hash of everything the step depends on:

- the tool versions (and the R package versions for R steps), and the step's parameters;
- the input FASTQs, each identified by path, size and modification time;
- for Salmon, the reference cache key, library type and trimming;
- for downstream steps, the hashes of the steps they read.

A step is skipped when its output directory exists and its marker matches. Changing `--lib-type` reruns Salmon and everything after it but not the QC; touching one FASTQ reruns only what depends on it. Threads are not part of any hash. If a step fails, the others that already finished are kept, and the error names the step and its log under `<outdir>/.sns/logs/`. `--force` ignores the markers.

The change detection uses file size and modification time, not file contents. Replacing a FASTQ with different content of the same size and timestamp is not noticed; use `--force` then.

The steps run in this order: the QC tools in parallel (at most `threads / 2` at a time), then one Salmon run per sample with all threads, then the aggregate steps.

## Provenance

`pipeline_info/run_provenance.json` records what the last invocation used and produced; see [Outputs](outputs.md#provenance). It is a record, not a guarantee of reproducibility: it stores hashes of the result files and the FASTQ paths, not the FASTQ contents.
