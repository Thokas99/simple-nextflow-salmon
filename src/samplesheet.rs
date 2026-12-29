//! FASTQ discovery and pairing (port of the former Python `make_samplesheet.py`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use regex::Regex;
use serde::Serialize;

/// Filename convention used to split a FASTQ name into sample, lane and mate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Naming {
    Auto,
    Illumina,
    Mgi,
    Simple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Illumina,
    Mgi,
    Simple,
}

const EXT: &str = r"\.f(?:ast)?q(?:\.gz)?";

static ILLUMINA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)^(?P<sample>.+)_S[0-9]+_L(?P<lane>[0-9]{{3}})_R(?P<read>[12])_(?P<chunk>[0-9]{{3}}){EXT}$")).expect("static regex")
});
static MGI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)^[^_]+_L(?P<lane>[0-9]{{2,3}})_(?P<sample>[A-Za-z0-9][A-Za-z0-9_.-]*)_(?P<read>[12]){EXT}$")).expect("static regex")
});
static SIMPLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)^(?P<sample>.+?)[_.-]R(?P<read>[12]){EXT}$")).expect("static regex"));
static LANE_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:^|[_-])(?:S[0-9]+|L[0-9]{3})(?:[_-]|$)").expect("static regex"));
static SAFE_SAMPLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.-]*$").expect("static regex"));
static FASTQ_EXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i){EXT}$")).expect("static regex"));

/// Sample IDs become directory names and shell-free argv items, so keep them boring.
pub fn is_safe_sample(sample: &str) -> bool {
    SAFE_SAMPLE.is_match(sample)
}

pub fn has_fastq_extension(name: &str) -> bool {
    FASTQ_EXT.is_match(name)
}

/// One FASTQ file with the fields recovered from its name.
#[derive(Clone, Debug)]
pub struct ParsedFastq {
    pub path: PathBuf,
    pub sample: String,
    pub read: u8,
    pub lane: Option<u32>,
    pub chunk: Option<u32>,
    pub style: Style,
}

impl ParsedFastq {
    /// Mates share (sample, lane, chunk); absent lane/chunk count as 0.
    fn pair_key(&self) -> (String, u32, u32) {
        (self.sample.clone(), self.lane.unwrap_or(0), self.chunk.unwrap_or(0))
    }
}

/// One paired-end FASTQ pair assigned to a sample (repeated sample IDs are technical lanes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    pub sample: String,
    pub fastq_1: PathBuf,
    pub fastq_2: PathBuf,
}

fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn or_none(value: u32) -> String {
    if value == 0 { "none".into() } else { value.to_string() }
}

pub fn parse_fastq(path: &Path, naming: Naming) -> Result<ParsedFastq> {
    parse_fastq_with_resolved(path, naming, None)
}

fn parse_fastq_with_resolved(path: &Path, naming: Naming, resolved: Option<&Path>) -> Result<ParsedFastq> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let resolved_path = || match resolved {
        Some(path) => Ok(path.to_path_buf()),
        None => fs::canonicalize(path).with_context(|| format!("cannot resolve '{}'", path.display())),
    };
    let number = |caps: &regex::Captures, key: &str| caps.name(key).and_then(|m| m.as_str().parse::<u32>().ok());
    let read = |caps: &regex::Captures| if &caps["read"] == "1" { 1 } else { 2 };

    if matches!(naming, Naming::Auto | Naming::Illumina)
        && let Some(c) = ILLUMINA.captures(&name)
    {
        return Ok(ParsedFastq {
            path: resolved_path()?,
            sample: c["sample"].into(),
            read: read(&c),
            lane: number(&c, "lane"),
            chunk: number(&c, "chunk"),
            style: Style::Illumina,
        });
    }
    if matches!(naming, Naming::Auto | Naming::Mgi)
        && let Some(c) = MGI.captures(&name)
    {
        return Ok(ParsedFastq {
            path: resolved_path()?,
            sample: c["sample"].into(),
            read: read(&c),
            lane: number(&c, "lane"),
            chunk: None,
            style: Style::Mgi,
        });
    }
    if matches!(naming, Naming::Auto | Naming::Simple)
        && let Some(c) = SIMPLE.captures(&name)
    {
        let sample = &c["sample"];
        if LANE_TOKEN.is_match(sample) {
            bail!(
                "ambiguous FASTQ name '{name}': Illumina S/L tokens require the complete \
                 '<sample>_S<number>_L<lane>_R<read>_<chunk>' form"
            );
        }
        return Ok(ParsedFastq { path: resolved_path()?, sample: sample.into(), read: read(&c), lane: None, chunk: None, style: Style::Simple });
    }
    bail!(
        "unsupported FASTQ name '{name}': expected simple, Illumina, or MGI naming \
         (and the matching R2); use --fastq-naming to select a convention"
    )
}

/// Collect every FASTQ below `dir`, following symlinked files and directories.
/// `visited` holds canonical directory paths so a symlink loop, or a directory reachable by
/// two routes, is walked once.
fn walk(dir: &Path, found: &mut Vec<PathBuf>, visited: &mut HashSet<PathBuf>) -> Result<()> {
    if !visited.insert(fs::canonicalize(dir).with_context(|| format!("cannot resolve '{}'", dir.display()))?) {
        return Ok(());
    }
    for entry in fs::read_dir(dir).with_context(|| format!("cannot read directory '{}'", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found, visited)?;
        } else if path.is_file() && has_fastq_extension(&entry.file_name().to_string_lossy()) {
            found.push(path);
        }
    }
    Ok(())
}

pub fn find_fastqs(fastq_dir: &Path, naming: Naming) -> Result<Vec<ParsedFastq>> {
    let mut candidates = Vec::new();
    walk(fastq_dir, &mut candidates, &mut HashSet::new())?;
    // Sort by the resolved path as text, as the Python did, so discovery order is stable.
    let mut keyed =
        candidates.into_iter().map(|path| fs::canonicalize(&path).map(|resolved| (lossy(&resolved), resolved, path))).collect::<std::io::Result<Vec<_>>>()?;
    keyed.sort_by(|a, b| a.0.cmp(&b.0));

    let (mut parsed, mut errors) = (Vec::new(), Vec::new());
    let mut basenames: HashMap<String, (PathBuf, PathBuf)> = HashMap::new();
    for (_, resolved, path) in keyed {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match basenames.get(&name) {
            Some((previous, previous_resolved)) if *previous_resolved != resolved => {
                errors.push(format!("basename collision '{name}': {} and {}", previous.display(), path.display()));
            }
            _ => {
                basenames.insert(name, (path.clone(), resolved.clone()));
            }
        }
        match parse_fastq_with_resolved(&path, naming, Some(&resolved)) {
            Ok(fastq) => parsed.push(fastq),
            Err(e) => errors.push(e.to_string()),
        }
    }
    if !errors.is_empty() {
        bail!("FASTQ discovery failed:\n- {}", errors.join("\n- "));
    }
    Ok(parsed)
}

pub fn build_rows(fastqs: &[ParsedFastq], lanes_as_samples: bool) -> Result<Vec<Row>> {
    let mut pairs: BTreeMap<(String, u32, u32), BTreeMap<u8, &ParsedFastq>> = BTreeMap::new();
    let mut styles: BTreeMap<&str, Vec<Style>> = BTreeMap::new();
    let mut errors = Vec::new();
    for fastq in fastqs {
        let seen = styles.entry(&fastq.sample).or_default();
        if !seen.contains(&fastq.style) {
            seen.push(fastq.style);
        }
        let mates = pairs.entry(fastq.pair_key()).or_default();
        if let Some(first) = mates.get(&fastq.read) {
            errors.push(format!(
                "duplicate R{} for sample '{}' lane {}: {} and {}",
                fastq.read,
                fastq.sample,
                or_none(fastq.lane.unwrap_or(0)),
                first.path.display(),
                fastq.path.display()
            ));
        } else {
            mates.insert(fastq.read, fastq);
        }
    }
    for (sample, seen) in &styles {
        if seen.len() > 1 {
            errors.push(format!("ambiguous naming for sample '{sample}': mixes simple and Illumina lane formats"));
        }
    }
    for ((sample, lane, chunk), mates) in &pairs {
        if mates.len() != 2 {
            let missing = if mates.contains_key(&1) { 2 } else { 1 };
            errors.push(format!("missing R{missing} mate for sample '{sample}' lane {} chunk {}", or_none(*lane), or_none(*chunk)));
        }
    }
    if !errors.is_empty() {
        bail!("FASTQ pairing failed:\n- {}", errors.join("\n- "));
    }

    let mut rows = Vec::new();
    for ((sample, lane, _), mates) in &pairs {
        let output = if lanes_as_samples && *lane != 0 { format!("{sample}_L{lane:03}") } else { sample.clone() };
        if !is_safe_sample(&output) {
            bail!("unsafe sample identifier derived from filename: '{output}'");
        }
        rows.push(Row { sample: output, fastq_1: mates[&1].path.clone(), fastq_2: mates[&2].path.clone() });
    }
    Ok(rows)
}

/// Quoted CSV with `\n` line endings, identical to the Python `QUOTE_ALL` output.
pub fn write_csv<W: Write>(rows: &[Row], out: W) -> Result<()> {
    let mut writer = csv::WriterBuilder::new().quote_style(csv::QuoteStyle::Always).from_writer(out);
    writer.write_record(["sample", "fastq_1", "fastq_2"])?;
    for row in rows {
        let (r1, r2) = (row.fastq_1.to_string_lossy(), row.fastq_2.to_string_lossy());
        writer.write_record([row.sample.as_str(), r1.as_ref(), r2.as_ref()])?;
    }
    writer.flush()?;
    Ok(())
}

pub fn write_csv_file(rows: &[Row], output: &Path, overwrite: bool) -> Result<()> {
    if output.exists() && !overwrite {
        bail!("samplesheet already exists: {} (use --overwrite to replace it)", output.display());
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    write_csv(rows, fs::File::create(output)?)
}
