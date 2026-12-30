//! Port of the former Python tests for `make_samplesheet.py`.

mod common;

use std::fs;
use std::process::Command;

use common::{touch, write_fastq};
use sns::samplesheet::{Naming, build_rows, find_fastqs};
use tempfile::tempdir;

#[test]
fn illumina_lanes_group_in_lane_order() {
    let dir = tempdir().unwrap();
    let names: Vec<String> = [2, 1].iter().flat_map(|l| [1, 2].map(|r| format!("Patient01_S1_L00{l}_R{r}_001.fastq.gz"))).collect();
    touch(dir.path(), &names.iter().map(String::as_str).collect::<Vec<_>>());
    let rows = build_rows(&find_fastqs(dir.path(), Naming::Auto).unwrap(), false).unwrap();
    assert_eq!(rows.iter().map(|r| r.sample.as_str()).collect::<Vec<_>>(), ["Patient01", "Patient01"]);
    assert!(rows[0].fastq_1.to_string_lossy().contains("L001_R1"));
}

#[test]
fn simple_names_and_extensions_nested() {
    let dir = tempdir().unwrap();
    for ext in ["fastq", "fastq.gz", "fq", "fq.gz"] {
        let stem = format!("nested/S{}", ext.replace('.', "_"));
        touch(dir.path(), &[&format!("{stem}_R1.{ext}"), &format!("{stem}_R2.{ext}")]);
    }
    assert_eq!(build_rows(&find_fastqs(dir.path(), Naming::Auto).unwrap(), false).unwrap().len(), 4);
}

#[test]
fn lanes_as_samples() {
    let dir = tempdir().unwrap();
    touch(dir.path(), &["P_S1_L001_R1_001.fq", "P_S1_L001_R2_001.fq"]);
    let rows = build_rows(&find_fastqs(dir.path(), Naming::Auto).unwrap(), true).unwrap();
    assert_eq!(rows[0].sample, "P_L001");
}

#[test]
fn mgi_lanes_group_by_biological_sample() {
    let dir = tempdir().unwrap();
    touch(dir.path(), &["V350387909_L01_UDB001_1.fq.gz", "V350387909_L01_UDB001_2.fq.gz", "V350387909_L02_UDB001_1.fq.gz", "V350387909_L02_UDB001_2.fq.gz"]);
    let rows = build_rows(&find_fastqs(dir.path(), Naming::Mgi).unwrap(), false).unwrap();
    assert_eq!(rows.iter().map(|r| r.sample.as_str()).collect::<Vec<_>>(), ["UDB001", "UDB001"]);
    assert!(rows[0].fastq_1.to_string_lossy().contains("L01"));
}

#[test]
fn explicit_naming_rejects_other_conventions() {
    let dir = tempdir().unwrap();
    touch(dir.path(), &["P_R1.fastq.gz", "P_R2.fastq.gz"]);
    assert!(find_fastqs(dir.path(), Naming::Illumina).is_err());
}

#[test]
fn missing_collision_and_ambiguous_fail() {
    let cases: [(&str, &[&str]); 3] = [
        ("missing", &["P_R1.fastq"]),
        ("collision", &["a/P_R1.fastq", "a/P_R2.fastq", "b/P_R1.fastq", "b/P_R2.fastq"]),
        ("ambiguous", &["P_L001_R1.fastq", "P_L001_R2.fastq"]),
    ];
    for (name, files) in cases {
        let dir = tempdir().unwrap();
        touch(dir.path(), files);
        let outcome = find_fastqs(dir.path(), Naming::Auto).and_then(|f| build_rows(&f, false));
        assert!(outcome.is_err(), "{name} should fail");
    }
}

#[test]
fn check_validates_sheet_and_reports_counts_without_rewriting_it() {
    let dir = tempdir().unwrap();
    for lane in ["L001", "L002"] {
        for mate in [1, 2] {
            write_fastq(&dir.path().join(format!("P_{lane}_R{mate}.fastq.gz")), &format!("P/{mate}"));
        }
    }
    let sheet = dir.path().join("my team's samples.csv");
    fs::write(&sheet, "sample,fastq_1,fastq_2\nP,P_L001_R1.fastq.gz,P_L001_R2.fastq.gz\nP,P_L002_R1.fastq.gz,P_L002_R2.fastq.gz\n").unwrap();

    let check = || Command::new(env!("CARGO_BIN_EXE_sns")).current_dir(dir.path()).args(["samplesheet", "my team's samples.csv", "--check"]).output().unwrap();
    let result = check();

    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert!(result.stderr.is_empty());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("1 sample"), "{stdout}");
    assert!(stdout.contains("2 FASTQ pairs"), "{stdout}");
    assert!(stdout.contains("sns run --samplesheet 'my team'\\''s samples.csv'"), "{stdout}");
    assert_eq!(
        fs::read_to_string(&sheet).unwrap(),
        "sample,fastq_1,fastq_2\nP,P_L001_R1.fastq.gz,P_L001_R2.fastq.gz\nP,P_L002_R1.fastq.gz,P_L002_R2.fastq.gz\n"
    );
    fs::remove_file(dir.path().join("P_L002_R2.fastq.gz")).unwrap();
    let result = check();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("file not found"));
}

#[test]
fn check_rejects_generation_options() {
    let dir = tempdir().unwrap();
    let sheet = dir.path().join("samples.csv");
    fs::write(&sheet, "sample,fastq_1,fastq_2\n").unwrap();

    let result = Command::new(env!("CARGO_BIN_EXE_sns")).arg("samplesheet").arg(&sheet).args(["--check", "--dry-run"]).output().unwrap();

    assert!(!result.status.success());
}

#[test]
fn dry_run_quoted_csv_and_no_overwrite() {
    let dir = tempdir().unwrap();
    touch(dir.path(), &["P_R1.fastq.gz", "P_R2.fastq.gz"]);
    let sns = |extra: &[&str]| Command::new(env!("CARGO_BIN_EXE_sns")).arg("samplesheet").arg(dir.path()).args(extra).output().unwrap();

    let dry = sns(&["--dry-run"]);
    assert!(dry.status.success());
    assert!(String::from_utf8(dry.stdout).unwrap().starts_with("\"sample\",\"fastq_1\",\"fastq_2\"\n\"P\","));

    let out = dir.path().join("samples.csv");
    assert!(sns(&["-o", out.to_str().unwrap()]).status.success());
    assert!(fs::read_to_string(&out).unwrap().starts_with("\"sample\""));
    assert!(!sns(&["-o", out.to_str().unwrap()]).status.success());
    assert!(sns(&["-o", out.to_str().unwrap(), "--overwrite"]).status.success());
}

#[cfg(unix)]
mod symlinks {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn follows_symlinked_directory_and_deduplicates_routes() {
        let dir = tempdir().unwrap();
        touch(&dir.path().join("real"), &["P_R1.fastq", "P_R2.fastq"]);
        fs::create_dir(dir.path().join("in")).unwrap();
        // Two links to one directory, and a broken link that must be ignored.
        symlink(dir.path().join("real"), dir.path().join("in/link_a")).unwrap();
        symlink(dir.path().join("real"), dir.path().join("in/link_b")).unwrap();
        symlink(dir.path().join("nowhere"), dir.path().join("in/broken")).unwrap();
        let fastqs = find_fastqs(&dir.path().join("in"), Naming::Auto).unwrap();
        assert_eq!(fastqs.len(), 2);
        assert_eq!(build_rows(&fastqs, false).unwrap().len(), 1);
    }

    #[test]
    fn symlink_loop_terminates() {
        let dir = tempdir().unwrap();
        touch(dir.path(), &["P_R1.fastq", "P_R2.fastq", "sub/Q_R1.fastq", "sub/Q_R2.fastq"]);
        symlink(dir.path(), dir.path().join("sub/up")).unwrap(); // sub/up -> the root: a cycle
        symlink(dir.path().join("sub"), dir.path().join("sub/self")).unwrap();
        let fastqs = find_fastqs(dir.path(), Naming::Auto).unwrap();
        assert_eq!(fastqs.len(), 4);
        assert_eq!(build_rows(&fastqs, false).unwrap().len(), 2);
    }
}
