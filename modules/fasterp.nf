process FASTERP {
    tag "${sample}: ${r1.simpleName}, ${r2.simpleName}"
    publishDir "${params.outdir}/qc/fasterp", mode: 'copy', overwrite: true

    cpus { params.fasterp_cpus }
    memory { params.fasterp_memory }

    input:
    tuple val(sample), path(r1), path(r2)
    val trim

    output:
    tuple val(sample), path("trimmed_${r1.name}"), path("trimmed_${r2.name}"), emit: trimmed_reads, optional: true
    path "*_fasterp_fastp.*", emit: reports

    script:
    def report_title = "${sample}_${r1.simpleName}"
    def json_name = "${report_title}_fasterp_fastp.json"
    def html_name = "${report_title}_fasterp_fastp.html"
    def trim_args = trim ? "-o \"trimmed_${r1.name}\" -O \"trimmed_${r2.name}\"" : '-A'
    """
    fasterp -i "${r1}" -I "${r2}" ${trim_args} \
      -G -Q -L --disable_trim_tail -w ${task.cpus} \
      -R "${report_title}" -j "${json_name}" -h "${html_name}"
    # MultiQC 1.35 needs summary-first JSON and a command field to find fasterp reports.
    python3 - "${json_name}" "${report_title}" <<'PY'
    import json
    import sys
    from pathlib import Path

    report_path = Path(sys.argv[1])
    report = json.loads(report_path.read_text())
    compatible = {"summary": report["summary"], "command": f"fasterp -R {sys.argv[2]}"}
    compatible.update({key: value for key, value in report.items() if key not in {"summary", "command"}})
    report_path.write_text(json.dumps(compatible, indent=2) + "\\n")
    PY
    """

    stub:
    def report_title = "${sample}_${r1.simpleName}"
    def json_name = "${report_title}_fasterp_fastp.json"
    def html_name = "${report_title}_fasterp_fastp.html"
    """
    touch "${json_name}" "${html_name}"
    if [ "${trim}" = "true" ]; then
        cp "${r1}" "trimmed_${r1.name}"
        cp "${r2}" "trimmed_${r2.name}"
    fi
    """
}
