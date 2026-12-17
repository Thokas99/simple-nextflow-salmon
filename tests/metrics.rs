//! `export_metrics` against output captured from the former Python `salmon_metrics.py` on the same inputs
//! (mixed int/float/null metadata, tiny and huge floats, `-0.0`, unsorted and repeated samples).

use std::fs;

use sns::metrics::export_metrics;
use tempfile::tempdir;

const METAS: [(&str, &str); 3] = [
    (
        "a",
        r#"{"num_processed":800,"num_mapped":720,"percent_mapped":90.0,"detected_library_type":"ISR","frag_length_mean":250.5,"frag_length_sd":40.0,"salmon_version":"2.13.0"}"#,
    ),
    ("b", r#"{"num_processed":3,"num_mapped":2.0,"detected_library_type":"A","frag_length_mean":-0.0,"frag_length_sd":123456789.123}"#),
    (
        "c",
        r#"{"num_processed":1000000000,"num_mapped":5,"percent_mapped":0.0000005,"detected_library_type":"IU","frag_length_mean":1e16,"frag_length_sd":null,"salmon_version":"2.13.0"}"#,
    ),
];

#[test]
fn output_is_byte_identical_to_the_python_script() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for (sample, meta) in METAS {
        fs::create_dir_all(root.join(sample).join("aux_info")).unwrap();
        fs::write(root.join(sample).join("aux_info/meta_info.json"), meta).unwrap();
    }
    let sheet = root.join("sheet.csv");
    fs::write(&sheet, "\"sample\",\"fastq_1\",\"fastq_2\"\n\"b\",\"/x/1.fq\",\"/x/2.fq\"\n\"a\",\"/x/1.fq\",\"/x/2.fq\"\n\"c\",\"/x/1.fq\",\"/x/2.fq\"\n\"a\",\"/x/3.fq\",\"/x/4.fq\"\n").unwrap();
    let summary = root.join("sum.tsv");
    fs::write(&summary, "sample\ttotal_estimated_fragments\tgenes_with_estimated_count_gt_0\na\t21.0\t5\nb\t10.5\t3\nc\t1e3\t0\n").unwrap();
    let (tsv, json) = (root.join("m.tsv"), root.join("m.json"));
    // Directory order must not matter, and a trailing slash must not change the sample name.
    let dirs = [root.join("c"), root.join("a/"), root.join("b")];
    export_metrics(&sheet, &dirs, &summary, &tsv, &json).unwrap();
    assert_eq!(fs::read_to_string(&tsv).unwrap(), include_str!("golden/salmon_metrics.tsv"));
    assert_eq!(fs::read_to_string(&json).unwrap(), include_str!("golden/pipeline_rna_qc_mqc.json"));
}

#[test]
fn failures_name_the_problem() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("a/aux_info")).unwrap();
    fs::write(root.join("a/aux_info/meta_info.json"), METAS[0].1).unwrap();
    let sheet = root.join("sheet.csv");
    fs::write(&sheet, "sample,fastq_1,fastq_2\na,1,2\nb,1,2\n").unwrap();
    let summary = root.join("sum.tsv");
    fs::write(&summary, "sample\ttotal_estimated_fragments\tgenes_with_estimated_count_gt_0\na\t1\t1\n").unwrap();
    let run = |dirs: &[std::path::PathBuf]| export_metrics(&sheet, dirs, &summary, &root.join("o.tsv"), &root.join("o.json")).unwrap_err().to_string();
    assert_eq!(run(&[root.join("a")]), "missing quantification directory for: b");
    assert_eq!(run(&[root.join("a"), root.join("b"), root.join("z")]), "unexpected quantification directory for: z");
}
