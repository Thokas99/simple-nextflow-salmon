#!/usr/bin/env bash
# Rewrite the "Full usage" blocks of docs/*-command.md from the built binary's --help.
# Usage: scripts/gen-help.sh [path/to/sns]   (default: target/release/sns)
set -euo pipefail
sns=$(realpath "${1:-target/release/sns}")
cd "$(dirname "$0")/.."

# page:command[,command...] — slurm.md also documents quant and aggregate
for entry in doctor:doctor samplesheet:samplesheet index:index run:run slurm:slurm,quant,aggregate; do
  page=docs/${entry%%:*}-command.md
  {
    # keep everything above the generated section
    sed '/^## Full usage$/,$d' "$page"
    printf '## Full usage\n'
    for cmd in $(tr , " " <<<"${entry#*:}"); do
      printf '\n```text\n$ sns %s --help\n' "${cmd}"
      "$sns" "${cmd}" --help | sed 's/[[:space:]]*$//'
      printf '```\n'
    done
  } > "$page.tmp"
  mv "$page.tmp" "$page"
done
