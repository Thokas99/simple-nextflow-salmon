//! Port of the former Python tests for `validate_samplesheet.py`, plus ordering and CSV edge cases.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::write_fastq;
use sns::samplesheet::{Naming, write_csv};
use sns::validate::{discover, discover_sample, validate, validate_sample};
use tempfile::{TempDir, tempdir};

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
}

fn fixture() -> Fixture {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write_fastq(&root.join("A,R1.fastq"), "A001/1");
    write_fastq(&root.join("A,R2.fastq"), "A001/2");
    write_fastq(&root.join("B_R1.fastq.gz"), "B001/1");
    write_fastq(&root.join("B_R2.fastq.gz"), "B001/2");
    Fixture { _dir: dir, root }
}

fn sheet(root: &Path, header: &[&str], rows: &[[&str; 3]]) -> PathBuf {
    let path = root.join("samples.csv");
    let mut writer = csv::WriterBuilder::new().quote_style(csv::QuoteStyle::Always).from_path(&path).unwrap();
    writer.write_record(header).unwrap();
    for row in rows {
        writer.write_record(row).unwrap();
    }
    writer.flush().unwrap();
    path
}

const HEADER: [&str; 3] = ["sample", "fastq_1", "fastq_2"];

fn message(result: anyhow::Result<sns::validate::Sheet>) -> String {
    result.expect_err("validation should fail").to_string()
}

#[test]
fn quoted_csv_and_ordered_replicates() {
    let f = fixture();
    let path = sheet(&f.root, &HEADER, &[["A", "A,R1.fastq", "A,R2.fastq"], ["B", "B_R1.fastq.gz", "B_R2.fastq.gz"]]);
    let result = validate(&path, &f.root).unwrap();
    assert_eq!(result.samples.iter().map(|s| s.sample.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    assert_eq!((result.biological_samples(), result.fastq_pairs(), result.technical_replicate_samples()), (2, 2, 0));
}

#[test]
fn accumulates_invalid_input_errors() {
    let f = fixture();
    let path = sheet(&f.root, &HEADER, &[["bad sample", "missing.txt", "missing.txt"]]);
    let message = message(validate(&path, &f.root));
    for needle in ["unsafe identifier", "unsupported FASTQ extension", "same file"] {
        assert!(message.contains(needle), "{needle} missing from: {message}");
    }
}

#[test]
fn exact_header_empty_data_duplicate_and_collision() {
    let f = fixture();
    assert!(validate(&sheet(&f.root, &["sample", "fastq_1", "wrong"], &[]), &f.root).is_err());
    let dup = ["A", "B_R1.fastq.gz", "B_R2.fastq.gz"];
    let message = message(validate(&sheet(&f.root, &HEADER, &[dup, dup]), &f.root));
    assert!(message.contains("repeated within sample"), "{message}");
}

#[test]
fn mgi_discovery_is_sorted_and_writes_normalized_csv() {
    let f = fixture();
    let fastqs = f.root.join("fastqs");
    for lane in [2, 1] {
        write_fastq(&fastqs.join(format!("V350387909_L{lane:02}_UDB001_1.fq.gz")), &format!("UDB001_{lane}/1"));
        write_fastq(&fastqs.join(format!("V350387909_L{lane:02}_UDB001_2.fq.gz")), &format!("UDB001_{lane}/2"));
    }
    let result = discover(&fastqs, Naming::Mgi).unwrap();
    let mut csv_bytes = Vec::new();
    write_csv(&result.rows, &mut csv_bytes).unwrap();
    let text = String::from_utf8(csv_bytes).unwrap();
    let first = text.lines().nth(1).unwrap();
    assert!(first.starts_with("\"UDB001\""));
    assert!(first.contains("L01"));
}

#[test]
fn rejects_zero_byte_fastq() {
    let f = fixture();
    fs::File::create(f.root.join("empty.fastq")).unwrap();
    let path = sheet(&f.root, &HEADER, &[["A", "empty.fastq", "A,R2.fastq"]]);
    assert!(message(validate(&path, &f.root)).contains("file is empty"));
}

#[test]
fn rejects_malformed_first_fastq_record() {
    let f = fixture();
    fs::write(f.root.join("malformed.fastq"), "not-a-header\nACGT\n+\nIIII\n").unwrap();
    let path = sheet(&f.root, &HEADER, &[["A", "malformed.fastq", "A,R2.fastq"]]);
    assert!(message(validate(&path, &f.root)).contains("header must start"));
}

#[test]
fn validate_sample_preflights_only_selected_sample() {
    let f = fixture();
    fs::write(f.root.join("malformed.fastq"), "not-a-header\nACGT\n+\nIIII\n").unwrap();
    let path = sheet(
        &f.root,
        &HEADER,
        &[["A", "A,R1.fastq", "A,R2.fastq"], ["B", "malformed.fastq", "B_R2.fastq.gz"]],
    );

    assert_eq!(validate_sample(&path, &f.root, "A").unwrap().biological_samples(), 2);
    assert!(message(validate_sample(&path, &f.root, "B")).contains("header must start"));
}

#[test]
fn validate_sample_still_rejects_structural_errors_elsewhere() {
    let f = fixture();
    let path = f.root.join("samples.csv");
    fs::write(&path, "sample,fastq_1,fastq_2\nA,A,R1.fastq,A,R2.fastq\n").unwrap();
    let error = message(validate_sample(&path, &f.root, "A"));
    assert!(error.contains("too many fields"), "{error}");
}

#[test]
fn rejects_mismatched_first_mate_ids() {
    let f = fixture();
    write_fastq(&f.root.join("different.fastq"), "other/2");
    let path = sheet(&f.root, &HEADER, &[["A", "A,R1.fastq", "different.fastq"]]);
    assert!(message(validate(&path, &f.root)).contains("identifiers differ"));
}

/// The invariant behind the trim-path lane-order fix: output order never follows row order.
#[test]
fn rows_and_lanes_are_sorted_whatever_the_input_order() {
    let f = fixture();
    for lane in ["L1", "L2"] {
        write_fastq(&f.root.join(format!("A_{lane}_R1.fastq")), "x/1");
        write_fastq(&f.root.join(format!("A_{lane}_R2.fastq")), "x/2");
    }
    let (l1, l2) = (["A", "A_L1_R1.fastq", "A_L1_R2.fastq"], ["A", "A_L2_R1.fastq", "A_L2_R2.fastq"]);
    let forward = validate(&sheet(&f.root, &HEADER, &[l1, l2]), &f.root).unwrap();
    let reverse = validate(&sheet(&f.root, &HEADER, &[l2, l1]), &f.root).unwrap();
    assert_eq!(forward.rows, reverse.rows);
    assert_eq!(forward.samples[0].fastq_pairs, 2);
    assert_eq!(forward.technical_replicate_samples(), 1);
    assert!(forward.samples[0].fastq_1[0].ends_with("A_L1_R1.fastq"));
}

#[test]
fn bom_short_rows_and_extra_fields() {
    let f = fixture();
    let path = f.root.join("samples.csv");
    fs::write(&path, "\u{feff}sample,fastq_1,fastq_2\nA,A_R1.fastq\nB,B_R1.fastq.gz,B_R2.fastq.gz,extra\n").unwrap();
    let message = message(validate(&path, &f.root));
    assert!(!message.contains("header:"), "BOM must not break the header: {message}");
    assert!(message.contains("row 2, fastq_2: value is empty"), "{message}");
    assert!(message.contains("row 3: too many fields"), "{message}");
}

#[test]
fn sheet_serializes_rows_and_samples() {
    let f = fixture();
    let path = sheet(&f.root, &HEADER, &[["B", "B_R1.fastq.gz", "B_R2.fastq.gz"]]);
    let json = serde_json::to_value(validate(&path, &f.root).unwrap()).unwrap();
    assert_eq!(json["samples"][0]["fastq_pairs"], 1);
    assert!(json["rows"][0]["fastq_1"].as_str().unwrap().ends_with("B_R1.fastq.gz"));
}

/// Python's `csv.DictReader(strict=True)` rejects these; the csv crate alone would accept them.
#[test]
fn strict_csv_rejects_what_python_strict_rejects() {
    let f = fixture();
    let good = "B,B_R1.fastq.gz,B_R2.fastq.gz\n";
    let bad_records = [
        "\"A\"B,A,R1.fastq,A_R2.fastq\n",   // text after a closing quote in the sample column
        "A,A_R1.fastq,\"A_R2\"x.fastq\n",   // same, in a later column
        "A,\"A_R1.fastq,A_R2.fastq\n",      // unterminated quote (odd count)
        "\"A\nB\",A_R1.fastq,A_R2.fastq\n", // record spanning two lines
    ];
    for bad in bad_records {
        // Blank lines and a good row first prove the row number and the raw-text slicing.
        let path = f.root.join("strict.csv");
        fs::write(&path, format!("sample,fastq_1,fastq_2\n\n{good}\n{bad}")).unwrap();
        let message = message(validate(&path, &f.root));
        assert!(message.contains("CSV parse error near row 3"), "{bad:?}: {message}");
    }
}

#[test]
fn discover_sample_preflights_only_selected_sample() {
    let f = fixture();
    let dir = f.root.join("discover");
    write_fastq(&dir.join("A_R1.fastq"), "A/1");
    write_fastq(&dir.join("A_R2.fastq"), "A/2");
    fs::write(dir.join("B_R1.fastq"), "not-a-header\nACGT\n+\nIIII\n").unwrap();
    write_fastq(&dir.join("B_R2.fastq"), "B/2");
    assert_eq!(discover_sample(&dir, Naming::Simple, "A").unwrap().biological_samples(), 2);
    assert!(message(discover_sample(&dir, Naming::Simple, "B")).contains("header must start"));
}

#[test]
fn strict_csv_accepts_valid_quoting() {
    let f = fixture();
    let path = f.root.join("ok.csv");
    // QUOTE_ALL output, a delimiter inside a quoted field, and no trailing newline.
    fs::write(&path, "\"sample\",\"fastq_1\",\"fastq_2\"\n\"A\",\"A,R1.fastq\",\"A,R2.fastq\"\nB,B_R1.fastq.gz,B_R2.fastq.gz").unwrap();
    assert_eq!(validate(&path, &f.root).unwrap().biological_samples(), 2);
    // CRLF line endings and a UTF-8 BOM.
    fs::write(&path, "\u{feff}sample,fastq_1,fastq_2\r\nB,B_R1.fastq.gz,B_R2.fastq.gz\r\n\r\n").unwrap();
    assert_eq!(validate(&path, &f.root).unwrap().biological_samples(), 1);
}
