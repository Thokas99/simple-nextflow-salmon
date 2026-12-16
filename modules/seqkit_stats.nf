process SEQKIT_STATS {
    tag "${sample}: ${r1.simpleName}, ${r2.simpleName}"
    publishDir "${params.outdir}/qc/seqkit", mode: 'copy', overwrite: true

    cpus { params.seqkit_cpus }
    memory { params.seqkit_memory }

    input:
    tuple val(sample), path(r1), path(r2)

    output:
    path "${sample}_${r1.simpleName}_seqkit_stats.tsv", emit: report

    script:
    def output_name = "${sample}_${r1.simpleName}_seqkit_stats.tsv"
    """
    seqkit stats --all --tabular -j ${task.cpus} "${r1}" "${r2}" > "${output_name}"
    """

    stub:
    def output_name = "${sample}_${r1.simpleName}_seqkit_stats.tsv"
    """
    printf 'file\\tformat\\ttype\\tnum_seqs\\tsum_len\\tmin_len\\tavg_len\\tmax_len\\n' > "${output_name}"
    printf '%s\\tFASTQ\\tDNA\\t20\\t1500\\t60\\t75\\t75\\n' "${r1.name}" >> "${output_name}"
    printf '%s\\tFASTQ\\tDNA\\t20\\t1500\\t60\\t75\\t75\\n' "${r2.name}" >> "${output_name}"
    """
}
