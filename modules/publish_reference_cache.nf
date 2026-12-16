process PUBLISH_REFERENCE_CACHE {
    tag "$cache_key"
    cpus 1
    memory '1 GB'

    input:
    tuple path(gentrome), path(decoys), path(gtf)
    tuple path(index), path(manifest)
    // Stage the cache root so container tasks can write to the host cache.
    tuple path(cache_root, stageAs: 'cache_root'), val(cache_key)

    output:
    val cache_key, emit: cache_key

    script:
    """
    target="${cache_root}/${cache_key}"
    tmp=\$(mktemp -d "${cache_root}/.${cache_key}.XXXXXX")
    trap 'rm -rf "\$tmp"' EXIT
    cp "${gentrome}" "\$tmp/gentrome.fa"
    cp "${decoys}" "\$tmp/decoys.txt"
    cp "${gtf}" "\$tmp/annotation.gtf.gz"
    cp -RL "${index}" "\$tmp/salmon_index"
    cp "${manifest}" "\$tmp/reference_manifest.json"
    test -s "\$tmp/reference_manifest.json" -a -s "\$tmp/salmon_index/info.json"
    mv -Tn "\$tmp" "\$target"
    if [ -e "\$tmp" ]; then
      echo "Immutable cache already exists: \$target" >&2
      exit 1
    fi
    trap - EXIT
    """
}
