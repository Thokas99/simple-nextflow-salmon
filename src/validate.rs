//! Samplesheet validation and per-sample grouping (port of the former Python `validate_samplesheet.py`).
//!
//! Preflight only catches obvious structural input errors; full read QC is left to FastQC.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, anyhow, bail};
use flate2::read::MultiGzDecoder;
use regex::Regex;
use serde::Serialize;

use crate::samplesheet::{Naming, Row, build_rows, find_fastqs, has_fastq_extension, is_safe_sample};

const REQUIRED: [&str; 3] = ["sample", "fastq_1", "fastq_2"];

/// A quote with neither a delimiter nor another quote on both sides cannot be valid CSV.
static STRAY_QUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[^,"]"[^,"\r\n]"#).expect("static regex"));

static MATE_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[._/][12]$").expect("static regex"));

/// All lanes of one biological sample, in sorted (sample, fastq_1, fastq_2) order.
#[derive(Clone, Debug, Serialize)]
pub struct Sample {
    pub sample: String,
    pub fastq_1: Vec<PathBuf>,
    pub fastq_2: Vec<PathBuf>,
    pub fastq_pairs: usize,
}

/// A validated, sorted and grouped samplesheet.
#[derive(Clone, Debug, Serialize)]
pub struct Sheet {
    pub rows: Vec<Row>,
    pub samples: Vec<Sample>,
}

impl Sheet {
    pub fn biological_samples(&self) -> usize {
        self.samples.len()
    }

    pub fn fastq_pairs(&self) -> usize {
        self.rows.len()
    }

    pub fn technical_replicate_samples(&self) -> usize {
        self.samples.iter().filter(|s| s.fastq_pairs > 1).count()
    }
}

/// `Path.expanduser().resolve()` without requiring the path to exist: symlinks are resolved
/// component by component and the not-yet-existing tail is normalised lexically.
fn resolve(path: &Path, launch_dir: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let expanded = match (text.as_ref(), std::env::var_os("HOME")) {
        ("~", Some(home)) => PathBuf::from(home),
        (t, Some(home)) if t.starts_with("~/") => PathBuf::from(home).join(&t[2..]),
        _ => path.to_path_buf(),
    };
    let absolute = if expanded.is_absolute() { expanded } else { launch_dir.join(expanded) };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
        if let Ok(real) = fs::canonicalize(&out) {
            out = real;
        }
    }
    out
}

fn readable_file(path: &Path) -> bool {
    path.is_file() && File::open(path).is_ok()
}

fn is_gz(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with(".gz"))
}

/// First `n` lines, line terminators stripped, each required to be valid UTF-8.
fn first_lines(path: &Path, n: usize) -> io::Result<Vec<String>> {
    let file = File::open(path)?;
    let mut reader: Box<dyn BufRead> = if is_gz(path) { Box::new(BufReader::new(MultiGzDecoder::new(file))) } else { Box::new(BufReader::new(file)) };
    let mut lines = Vec::with_capacity(n);
    for _ in 0..n {
        let mut buffer = Vec::new();
        reader.read_until(b'\n', &mut buffer)?;
        let line = String::from_utf8(buffer).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        lines.push(line.trim_end_matches(['\r', '\n']).to_string());
    }
    Ok(lines)
}

fn preflight(path: &Path) -> Option<String> {
    if fs::metadata(path).map(|m| m.len() == 0).unwrap_or(false) {
        return Some("file is empty".into());
    }
    let lines = match first_lines(path, 4) {
        Ok(lines) => lines,
        Err(e) => return Some(format!("cannot read first FASTQ record: {e}")),
    };
    let [header, sequence, separator, quality] = [&lines[0], &lines[1], &lines[2], &lines[3]];
    if !header.starts_with('@') {
        Some("first FASTQ record header must start with '@'".into())
    } else if sequence.is_empty() {
        Some("first FASTQ record sequence is empty".into())
    } else if !separator.starts_with('+') {
        Some("first FASTQ record separator must start with '+'".into())
    } else if quality.is_empty() {
        Some("first FASTQ record quality is empty".into())
    } else if sequence.chars().count() != quality.chars().count() {
        Some("first FASTQ record sequence and quality lengths differ".into())
    } else {
        None
    }
}

/// First whitespace-delimited header field without the `/1`, `.2` or `_1` mate suffix.
fn mate_id(header: &str) -> String {
    let rest = header.chars().next().map_or("", |c| &header[c.len_utf8()..]);
    let id = rest.split_whitespace().next().unwrap_or("");
    MATE_SUFFIX.replace(id, "").into_owned()
}

fn first_id(path: &Path) -> io::Result<String> {
    Ok(mate_id(&first_lines(path, 1)?[0]))
}

fn preflight_pair(r1: &Path, r2: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    for (label, path) in [("fastq_1", r1), ("fastq_2", r2)] {
        if let Some(problem) = preflight(path) {
            errors.push(format!("{label}: {problem} '{}'", path.display()));
        }
    }
    if errors.is_empty() {
        match (first_id(r1), first_id(r2)) {
            (Ok(a), Ok(b)) if a != b => errors.push(format!("fastq_1 and fastq_2 first read identifiers differ: '{}' vs '{}'", r1.display(), r2.display())),
            (Err(e), _) | (_, Err(e)) => errors.push(format!("cannot compare first FASTQ mate identifiers: {e}")),
            _ => {}
        }
    }
    errors
}

/// Shared tail of `validate` and `discover`: preflight, then sort and group by sample.
fn finalize(mut rows: Vec<Row>, mut errors: Vec<String>, only: Option<&str>) -> Result<Sheet> {
    if rows.is_empty() {
        errors.push("samplesheet has no data rows".into());
    }
    let mut checked = HashSet::new();
    for row in &rows {
        if only.is_some_and(|sample| sample != row.sample) || !checked.insert((row.fastq_1.clone(), row.fastq_2.clone())) {
            continue;
        }
        if readable_file(&row.fastq_1) && readable_file(&row.fastq_2) {
            errors.extend(preflight_pair(&row.fastq_1, &row.fastq_2).into_iter().map(|p| format!("{}: {p}", row.sample)));
        }
    }
    if !errors.is_empty() {
        let mut seen = HashSet::new();
        errors.retain(|e| seen.insert(e.clone()));
        bail!("Samplesheet validation failed:\n- {}", errors.join("\n- "));
    }

    // Sorting by path text makes lane order independent of file or task arrival order.
    rows.sort_by_cached_key(|r| (r.sample.clone(), r.fastq_1.to_string_lossy().into_owned(), r.fastq_2.to_string_lossy().into_owned()));
    let mut samples: Vec<Sample> = Vec::new();
    for row in &rows {
        match samples.last_mut() {
            Some(s) if s.sample == row.sample => {
                s.fastq_1.push(row.fastq_1.clone());
                s.fastq_2.push(row.fastq_2.clone());
                s.fastq_pairs += 1;
            }
            _ => samples.push(Sample { sample: row.sample.clone(), fastq_1: vec![row.fastq_1.clone()], fastq_2: vec![row.fastq_2.clone()], fastq_pairs: 1 }),
        }
    }
    Ok(Sheet { rows, samples })
}

/// Validate a `sample,fastq_1,fastq_2` CSV; relative FASTQ paths resolve against `launch_dir`.
/// Every problem found is reported together.
pub fn validate(path: &Path, launch_dir: &Path) -> Result<Sheet> {
    validate_inner(path, launch_dir, None)
}

/// Validate the full sheet structure while preflighting only the selected sample's FASTQs.
pub fn validate_sample(path: &Path, launch_dir: &Path, sample: &str) -> Result<Sheet> {
    validate_inner(path, launch_dir, Some(sample))
}

fn validate_inner(path: &Path, launch_dir: &Path, only: Option<&str>) -> Result<Sheet> {
    let read_error = |e: &dyn std::fmt::Display| anyhow!("cannot read samplesheet '{}': {e}", path.display());
    let text = fs::read_to_string(path).map_err(|e| read_error(&e))?;
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(text.as_bytes());
    let header: Vec<String> = reader.headers().map_err(|e| read_error(&e))?.iter().map(String::from).collect();

    let mut errors = Vec::new();
    if header != REQUIRED {
        errors.push(format!("header: expected exactly {}; found {}", REQUIRED.join(","), if header.is_empty() { "<empty>".into() } else { header.join(",") }));
    }
    let mut rows = Vec::new();
    let mut owners: HashMap<PathBuf, (String, usize)> = HashMap::new();
    let mut basenames: HashMap<String, (PathBuf, usize)> = HashMap::new();
    let mut row_keys: HashSet<(String, PathBuf, PathBuf)> = HashSet::new();

    // Line numbers count data records from 2, as the Python `enumerate(reader, 2)` did.
    let mut record = csv::StringRecord::new();
    let mut consumed = reader.position().byte() as usize;
    let mut index = 0;
    loop {
        let line = index + 2;
        index += 1;
        match reader.read_record(&mut record) {
            Ok(true) => {}
            Ok(false) => break,
            Err(_) => {
                errors.push(format!("CSV parse error near row {line}"));
                break;
            }
        }
        // The csv crate is lenient where Python's `strict=True` raises. Check the record's raw
        // text: it must be one line, have balanced quotes, and no quote may sit between two
        // non-delimiter characters (`"A"B`, `x"y`).
        let end = reader.position().byte() as usize;
        let raw = text.get(consumed..end).unwrap_or("").trim_matches(['\r', '\n']);
        consumed = end;
        if raw.contains('\n') || raw.matches('"').count() % 2 == 1 || STRAY_QUOTE.is_match(raw) {
            errors.push(format!("CSV parse error near row {line}"));
            break;
        }
        if record.len() > header.len() {
            errors.push(format!("row {line}: too many fields"));
            continue;
        }
        let value = |key: &str| header.iter().position(|h| h == key).and_then(|i| record.get(i)).unwrap_or("").trim().to_string();
        let values: Vec<String> = REQUIRED.iter().map(|k| value(k)).collect();
        for (key, v) in REQUIRED.iter().zip(&values) {
            if v.is_empty() {
                errors.push(format!("row {line}, {key}: value is empty"));
            }
        }
        let sample = &values[0];
        if !sample.is_empty() && !is_safe_sample(sample) {
            errors.push(format!("row {line}, sample: unsafe identifier '{sample}'"));
        }
        if values.iter().any(String::is_empty) {
            continue;
        }

        let mut pair = Vec::new();
        for (field, supplied) in [("fastq_1", &values[1]), ("fastq_2", &values[2])] {
            let resolved = resolve(Path::new(supplied), launch_dir);
            let name = resolved.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !has_fastq_extension(&name) {
                errors.push(format!("row {line}, {field}: unsupported FASTQ extension '{name}'"));
            }
            if !resolved.is_file() {
                errors.push(format!("row {line}, {field}: file not found '{}'", resolved.display()));
            } else if File::open(&resolved).is_err() {
                errors.push(format!("row {line}, {field}: file is not readable '{}'", resolved.display()));
            }
            if let Some((owner, first_line)) = owners.get(&resolved) {
                let relation = if owner == sample { "within sample".to_string() } else { format!("across samples '{owner}' and '{sample}'") };
                errors.push(format!("row {line}, {field}: FASTQ repeated {relation}; first assigned at row {first_line}"));
            } else {
                owners.insert(resolved.clone(), (sample.clone(), line));
            }
            match basenames.get(&name) {
                Some((other, other_line)) if *other != resolved => {
                    errors.push(format!("row {line}, {field}: basename collision '{name}' with row {other_line}"));
                }
                _ => {
                    basenames.insert(name, (resolved.clone(), line));
                }
            }
            pair.push(resolved);
        }
        let (r2, r1) = (pair.pop().expect("two mates"), pair.pop().expect("two mates"));
        if r1 == r2 {
            errors.push(format!("row {line}: fastq_1 and fastq_2 resolve to the same file"));
        }
        if !row_keys.insert((sample.clone(), r1.clone(), r2.clone())) {
            errors.push(format!("row {line}: duplicate samplesheet row"));
        }
        rows.push(Row { sample: sample.clone(), fastq_1: r1, fastq_2: r2 });
    }
    finalize(rows, errors, only)
}

/// Discover FASTQ pairs below `dir` and return them as a validated sheet.
pub fn discover(dir: &Path, naming: Naming) -> Result<Sheet> {
    discover_inner(dir, naming, None)
}

/// Discover FASTQ pairs below `dir` and preflight only the selected sample.
pub fn discover_sample(dir: &Path, naming: Naming, sample: &str) -> Result<Sheet> {
    discover_inner(dir, naming, Some(sample))
}

fn discover_inner(dir: &Path, naming: Naming, only: Option<&str>) -> Result<Sheet> {
    if !dir.is_dir() {
        bail!("FASTQ directory does not exist: {}", dir.display());
    }
    let parsed = find_fastqs(dir, naming)?;
    if parsed.is_empty() {
        bail!("no FASTQ files found under: {}", dir.display());
    }
    finalize(build_rows(&parsed, false)?, Vec::new(), only)
}
