//! Helpers shared by the samplesheet tests.
#![allow(dead_code)]

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use flate2::{Compression, write::GzEncoder};

pub fn touch(root: &Path, names: &[&str]) {
    for name in names {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(path).unwrap();
    }
}

/// One-record FASTQ, gzip-compressed when the name ends in `.gz`.
pub fn write_fastq(path: &Path, id: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let record = format!("@{id}\nACGT\n+\nIIII\n");
    let file = File::create(path).unwrap();
    if path.extension().is_some_and(|e| e == "gz") {
        let mut gz = GzEncoder::new(file, Compression::default());
        gz.write_all(record.as_bytes()).unwrap();
        gz.finish().unwrap();
    } else {
        let mut file = file;
        file.write_all(record.as_bytes()).unwrap();
    }
}

/// Gzip-compress `content` into `path`.
pub fn gz(path: &Path, content: &str) {
    let mut encoder = GzEncoder::new(File::create(path).unwrap(), Compression::default());
    encoder.write_all(content.as_bytes()).unwrap();
    encoder.finish().unwrap();
}
