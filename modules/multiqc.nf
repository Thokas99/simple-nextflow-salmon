process MULTIQC {
    tag "${inputs.size()} inputs"
    publishDir "${params.outdir}/qc/multiqc", mode: 'copy', overwrite: true

    cpus { params.multiqc_cpus }
    memory { params.multiqc_memory }

    input:
    path inputs
    path config

    output:
    path "multiqc_report.html", emit: report
    path "multiqc_data", emit: data

    script:
    """
    multiqc . --config "${config}" --outdir . --filename multiqc_report.html --force
    """

    stub:
    """
    mkdir -p multiqc_data
    echo '<html><body>stub MultiQC</body></html>' > multiqc_report.html
    echo '{}' > multiqc_data/multiqc_data.json
    """
}
