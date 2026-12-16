nextflow.enable.dsl = 2

include { FASTQC } from './modules/fastqc'
include { FASTERP } from './modules/fasterp'
include { SEQKIT_STATS } from './modules/seqkit_stats'
include { MULTIQC } from './modules/multiqc'
include { BUILD_FULL_DECOY_REFERENCE } from './modules/build_full_decoy_reference'
include { SALMON_INDEX } from './modules/salmon_index'
include { PUBLISH_REFERENCE_CACHE } from './modules/publish_reference_cache'
include { NORMALIZE_INPUT } from './modules/normalize_input'
include { SALMON_QUANT } from './modules/salmon_quant'
include { SALMON_METRICS } from './modules/salmon_metrics'
include { TXIMPORT } from './modules/tximport'
include { ESTIMATED_COUNT_SUMMARY } from './modules/estimated_count_summary'
include { PROVENANCE } from './modules/provenance'

def repository_version() {
    def version = new File(projectDir.toString(), 'VERSION').text.trim()
    if (!version) error 'VERSION must contain the pipeline version'
    version
}

def print_help() {
    println """simple-nextflow-salmon ${repository_version()}

Input:
  --fastq_dir       Directory for paired FASTQ auto-discovery
  --samplesheet     CSV with sample, fastq_1, fastq_2
  --fastq_naming    auto | illumina | mgi | simple

Reference:
  --reference_dir   Raw GENCODE reference directory
  --gencode_release GENCODE release number
  --genome_patch    GRCh38 patch number
  --salmon_k        Odd Salmon index k-mer (1-31)
  --download_reference  Download missing official GENCODE files (false by default)

Analysis:
  --lib_type        Salmon library type (default: A)
  --outdir          Output directory (default: results)
  --trim            Trim adapters with fasterp (default: false)

Utilities:
  --validate_only   Normalize and validate inputs without scheduling analysis
  --refresh_reference  Require a new immutable reference cache entry
  --help            Show this help
  --version         Show the pipeline version

Advanced CPU and memory parameters are documented in README.md and nextflow.config.
"""
}

def cli_flag(value) {
    value?.toString()?.toLowerCase() in ['true', '1', 'yes']
}

def fail_errors(errors, heading = 'Parameter validation failed') {
    if (errors) error "${heading}:\n- ${errors.unique().join('\n- ')}"
}

def as_bool(value, name, errors) {
    if (value instanceof Boolean) return value
    if (value?.toString()?.toLowerCase() in ['true', '1', 'yes']) return true
    if (value?.toString()?.toLowerCase() in ['false', '0', 'no']) return false
    errors << "--${name} must be true or false"
    false
}

def user_file(value, check = false) {
    def path = new File(value.toString())
    def resolved = path.isAbsolute() ? path : new File(launchDir.toString(), value.toString())
    file(resolved.toString(), checkIfExists: check)
}

def safe_user_path(value, name, errors, allow_existing = true) {
    if (!value?.toString()?.trim()) {
        errors << "--${name} must not be empty"
        return null
    }
    def text = value.toString()
    if (text =~ /[\n\r\u0000'"`\$;&|<>]/) errors << "--${name} contains shell-sensitive characters: ${text}"
    def path = user_file(text)
    if (path.exists() && !allow_existing) errors << "--${name} already exists: ${path}"
    path
}

def installed_salmon_version() {
    def line = new File(projectDir.toString(), 'envs/salmon-rnaseq.yml').readLines().find { line_text -> line_text.trim() ==~ /^- salmon=.*/ }
    def version = line ? line.trim().replaceFirst(/^- salmon=/, '') : ''
    if (!version || version == line?.trim()) error 'envs/salmon-rnaseq.yml must pin Salmon as - salmon=<version>'
    version
}

def sha256(path) {
    def digest = java.security.MessageDigest.getInstance('SHA-256')
    path.toFile().withInputStream { stream ->
        new java.security.DigestInputStream(stream, digest).transferTo(java.io.OutputStream.nullOutputStream())
    }
    digest.digest().encodeHex().toString()
}

def validate_params() {
    def errors = []
    def boolean_names = ['validate_only', 'refresh_reference', 'download_reference', 'trim']
    def booleans = boolean_names.collectEntries { name -> [(name): as_bool(params[name], name, errors)] }
    if (!(params.lib_type ==~ /^(A|[IU][SFUO][RFUO])$/)) errors << "--lib_type '${params.lib_type}' is invalid; use A or a Salmon paired-end library code"
    def salmon_k = params.salmon_k.toString().isInteger() ? params.salmon_k.toString().toInteger() : 0
    if (salmon_k < 1 || salmon_k > 31 || salmon_k % 2 == 0) errors << '--salmon_k must be an odd integer from 1 to 31'
    if (!params.gencode_release.toString().isInteger() || params.gencode_release.toString().toInteger() < 1) errors << '--gencode_release must be a positive integer'
    if (!params.genome_patch.toString().isInteger() || params.genome_patch.toString().toInteger() < 1) errors << '--genome_patch must be a positive integer'
    def supplied_inputs = [samplesheet: params.samplesheet, fastq_dir: params.fastq_dir].findAll { _key, value -> value?.toString()?.trim() }
    if (supplied_inputs.size() != 1) errors << 'provide exactly one of --samplesheet or --fastq_dir'
    if (!(params.fastq_naming in ['auto', 'illumina', 'mgi', 'simple'])) errors << '--fastq_naming must be auto, illumina, mgi, or simple'
    ['fastqc', 'fasterp', 'seqkit', 'reference', 'index', 'salmon', 'tximport', 'summary', 'multiqc'].each { process ->
        def cpus = params["${process}_cpus"]
        if (!cpus.toString().isInteger() || cpus.toString().toInteger() < 1) errors << "--${process}_cpus must be a positive integer"
        def memory = params["${process}_memory"]?.toString()
        if (!(memory ==~ /(?i)^\d+(\.\d+)?\s*(KB|MB|GB|TB)$/)) errors << "--${process}_memory must include a positive unit, for example '4 GB'"
    }
    def outdir = safe_user_path(params.outdir, 'outdir', errors)
    def reference_dir = safe_user_path(params.reference_dir, 'reference_dir', errors)
    def cache_root = safe_user_path(params.reference_cache_dir ?: new File(reference_dir?.toFile()?.parent ?: launchDir.toFile(), 'derived').toString(), 'reference_cache_dir', errors)
    if (outdir && cache_root && outdir.toString() == cache_root.toString()) errors << '--outdir and --reference_cache_dir must be different'
    def input_kind = supplied_inputs ? supplied_inputs.keySet().first() : 'samplesheet'
    def input_arg = supplied_inputs ? supplied_inputs.values().first().toString() : ''
    def input_path = input_arg ? user_file(input_arg) : null
    if (input_path && input_kind == 'samplesheet' && !input_path.isFile()) errors << "--samplesheet is not a file: ${input_path}"
    if (input_path && input_kind == 'fastq_dir' && !input_path.isDirectory()) errors << "--fastq_dir is not a directory: ${input_path}"
    fail_errors(errors)
    [booleans: booleans, outdir: outdir, reference_dir: reference_dir, cache_root: cache_root,
     input_kind: input_kind, input_arg: input_arg, input_path: input_path]
}

def expected_reference_paths(raw_dir) {
    [
        user_file("${raw_dir}/gencode.v${params.gencode_release}.transcripts.fa.gz"),
        user_file("${raw_dir}/GRCh38.p${params.genome_patch}.genome.fa.gz"),
        user_file("${raw_dir}/gencode.v${params.gencode_release}.chr_patch_hapl_scaff.annotation.gtf.gz")
    ]
}

def ensure_references(raw_dir, download) {
    def refs = expected_reference_paths(raw_dir)
    def missing = refs.findAll { ref -> !ref.isFile() || ref.toFile().length() == 0 }
    if (!missing) return
    if (!download) {
        error """Reference files are missing under ${raw_dir}:
- ${missing.collect { ref -> ref.toString() }.join('\n- ')}

Obtain the selected official GENCODE release manually from https://www.gencodegenes.org/human/ or rerun with --download_reference true.
Official files are served from https://ftp.ebi.ac.uk/pub/databases/gencode/Gencode_human/release_${params.gencode_release}/ and must retain the expected filenames."""
    }
    def command = ['python3', new File(projectDir.toString(), 'scripts/download_reference.py').toString(),
                   '--reference-dir', raw_dir.toString(), '--gencode-release', params.gencode_release.toString(),
                   '--genome-patch', params.genome_patch.toString()]
    def process = command.execute()
    def stdout = new StringBuffer()
    def stderr = new StringBuffer()
    process.waitForProcessOutput(stdout, stderr)
    if (process.exitValue() != 0) error "Automatic GENCODE reference download failed:\n${stderr ?: stdout}"
    if (stdout) log.info stdout.toString().trim()
}

def reference_inputs(raw_dir) {
    def refs = expected_reference_paths(raw_dir)
    def errors = []
    refs.each { ref ->
        if (!ref.isFile()) errors << "Reference file not found: ${ref}"
        else if (!ref.toFile().canRead() || ref.toFile().length() == 0) errors << "Reference file is unreadable or empty: ${ref}"
    }
    fail_errors(errors, 'Reference validation failed')
    refs
}

def cache_manifest(cache_dir, expected, salmon_version) {
    def required_index = ['index.ctab', 'index.ectab', 'index.refinfo', 'index.ssi', 'refseq.bin', 'refseq_offsets.json', 'info.json']
    try {
        def manifest_file = cache_dir.resolve('reference_manifest.json')
        def index = cache_dir.resolve('salmon_index')
        if (!manifest_file.isFile() || !cache_dir.resolve('gentrome.fa').isFile() || !cache_dir.resolve('decoys.txt').isFile() ||
            !cache_dir.resolve('annotation.gtf.gz').isFile() || !index.isDirectory() ||
            !required_index.every { name -> index.resolve(name).isFile() && index.resolve(name).toFile().length() > 0 }) return null
        def manifest = new groovy.json.JsonSlurper().parse(manifest_file.toFile())
        def info = new groovy.json.JsonSlurper().parse(index.resolve('info.json').toFile())
        if (!(manifest instanceof Map) || !expected.every { key, value -> manifest[key]?.toString() == value.toString() }) return null
        if (!(info instanceof Map) || info.salmon_version.toString() != salmon_version.toString() || info.k.toString() != params.salmon_k.toString() ||
            info.has_ec_table != true || !(info.num_refs instanceof Number) || info.num_refs <= 0 ||
            !(info.num_decoys instanceof Number) || info.num_decoys <= 0) return null
        manifest
    } catch (Exception _ignored) {
        null
    }
}

workflow {
    if (cli_flag(params.help)) {
        print_help()
        System.exit(0)
    }
    if (cli_flag(params.version)) {
        println repository_version()
        System.exit(0)
    }
    def checked = validate_params()
    def normalized = NORMALIZE_INPUT(tuple(checked.input_arg, checked.input_path), params.fastq_naming, checked.input_kind,
        file("${projectDir}/scripts/validate_samplesheet.py"))
    def normalized_sheet = normalized.samplesheet
    def rows = normalized.metadata.map { metadata_file -> new groovy.json.JsonSlurper().parse(metadata_file.toFile()).rows }
        .flatten()
        .map { row -> tuple(row.sample.toString(), file(row.fastq_1.toString(), checkIfExists: true), file(row.fastq_2.toString(), checkIfExists: true)) }
    def samples = normalized.metadata.map { metadata_file -> new groovy.json.JsonSlurper().parse(metadata_file.toFile()).samples }
        .flatten()
        .map { sample -> tuple(sample.sample.toString(), sample.fastq_1.collect { path_text -> file(path_text.toString(), checkIfExists: true) }, sample.fastq_2.collect { path_text -> file(path_text.toString(), checkIfExists: true) }, sample.fastq_pairs) }
    ensure_references(checked.reference_dir, checked.booleans.download_reference)
    def refs = reference_inputs(checked.reference_dir)
    def fingerprints = [transcript_sha256: sha256(refs[0]), genome_sha256: sha256(refs[1]), gtf_sha256: sha256(refs[2])]
    def salmon_version = installed_salmon_version()
    def identity = [pipeline_version: workflow.manifest.version, gencode_release: params.gencode_release,
                    genome_patch: params.genome_patch, salmon_version: salmon_version,
                    seqkit_version: '2.14.0', salmon_k: params.salmon_k, index_options: '--gencode'] + fingerprints
    def cache_key = java.security.MessageDigest.getInstance('SHA-256').digest(groovy.json.JsonOutput.toJson(identity).bytes).encodeHex().toString()
    def cache_dir = checked.cache_root.resolve(cache_key)
    if (checked.booleans.refresh_reference && cache_dir.exists()) error "--refresh_reference will not overwrite immutable cache ${cache_dir}; select an empty --reference_cache_dir"
    def reuse_manifest = checked.booleans.refresh_reference ? null : cache_manifest(cache_dir, identity, salmon_version)

    checked.outdir.resolve('pipeline_info').toFile().mkdirs()
    def provenance_base = [started_at: java.time.Instant.now().toString(), state: 'completed', pipeline_name: workflow.manifest.name, pipeline_version: workflow.manifest.version,
        git_revision: workflow.revision ?: 'local', nextflow_version: workflow.nextflow.version,
        launch_command: "nextflow run ${workflow.projectDir.name} -profile ${workflow.profile ?: 'standard'}",
        profile: workflow.profile ?: 'standard', container_image: params.container_image,
        parameters: params.findAll { key, _value -> !(key.toString() =~ /(?i)(token|secret|password|key)/) }
            .collectEntries { key, value -> [(key): key.toString().endsWith('dir') || key == 'samplesheet' ? new File(value?.toString() ?: '').name : value] },
        references: [[filename: refs[0].name, sha256: fingerprints.transcript_sha256], [filename: refs[1].name, sha256: fingerprints.genome_sha256], [filename: refs[2].name, sha256: fingerprints.gtf_sha256]],
        reference_cache_key: cache_key, salmon_version: salmon_version]
    def provenance = normalized.metadata.map { metadata_file ->
        def sample_data = new groovy.json.JsonSlurper().parse(metadata_file.toFile())
        provenance_base + [biological_samples: sample_data.biological_samples, fastq_pairs: sample_data.fastq_pairs,
                           technical_replicate_samples: sample_data.technical_replicate_samples]
    }

    if (checked.booleans.validate_only) {
        log.info "Input normalization scheduled using ${checked.input_kind}: ${checked.input_arg}"
        log.info reuse_manifest ? "Compatible immutable cache: ${cache_key}" : "Reference cache will be built: ${cache_key}"
    } else {
        FASTQC(rows)
        FASTERP(rows, channel.value(checked.booleans.trim))
        SEQKIT_STATS(rows)
        def salmon_samples = samples
        if (checked.booleans.trim) {
            salmon_samples = FASTERP.out.trimmed_reads
                .map { sample, r1, r2 -> tuple(sample, r1, r2) }
                .groupTuple(by: 0)
                .map { sample, r1, r2 -> tuple(sample, r1, r2, r1.size()) }
        }
        if (reuse_manifest) {
            log.info "Reusing immutable reference cache ${cache_key}"
            reference_gtf = channel.value(file(cache_dir.resolve('annotation.gtf.gz')))
            salmon_index = channel.value(tuple(file(cache_dir.resolve('salmon_index')), file(cache_dir.resolve('reference_manifest.json'))))
        } else {
            BUILD_FULL_DECOY_REFERENCE(channel.value(tuple(refs[0], refs[1], refs[2])))
            SALMON_INDEX(BUILD_FULL_DECOY_REFERENCE.out.reference_files, channel.value(identity))
            reference_gtf = SALMON_INDEX.out.reference_gtf
            salmon_index = SALMON_INDEX.out.index
            java.nio.file.Files.createDirectories(checked.cache_root)
            PUBLISH_REFERENCE_CACHE(BUILD_FULL_DECOY_REFERENCE.out.reference_files, SALMON_INDEX.out.index,
                channel.value(tuple(checked.cache_root, cache_key)))
        }

        SALMON_QUANT(salmon_samples, salmon_index)
        quant_dirs = SALMON_QUANT.out.quant_dirs.map { _sample, _pair_count, dir -> dir }
        all_quant_dirs = quant_dirs.collect()
        TXIMPORT(all_quant_dirs, reference_gtf, normalized_sheet, file("${projectDir}/scripts/tximport_gene_summary.R"))
        ESTIMATED_COUNT_SUMMARY(all_quant_dirs, TXIMPORT.out.gene_estimated_counts, normalized_sheet,
            file("${projectDir}/scripts/estimated_count_summary.R"))
        SALMON_METRICS(all_quant_dirs, normalized_sheet, ESTIMATED_COUNT_SUMMARY.out.sample_count_summary,
            file("${projectDir}/scripts/salmon_metrics.py"))
        reports = FASTQC.out.reports.mix(FASTERP.out.reports).mix(SEQKIT_STATS.out.report).mix(quant_dirs).mix(SALMON_METRICS.out.multiqc_general)
        MULTIQC(reports.collect(), file("${projectDir}/conf/multiqc_config.yml"))
        PROVENANCE(provenance, MULTIQC.out.report, ESTIMATED_COUNT_SUMMARY.out.sample_count_summary, SALMON_METRICS.out.metrics)
    }
}
