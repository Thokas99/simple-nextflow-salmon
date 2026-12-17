//! Native Salmon metadata and pipeline RNA summary metrics: a port of the former Python `salmon_metrics.py`.
//!
//! Reads each sample's `aux_info/meta_info.json`, the normalized samplesheet and the tximport
//! `sample_count_summary.tsv`, and writes `salmon_metrics.tsv` plus the MultiQC general-stats JSON.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

const FIELDS: [&str; 9] =
    ["sample", "num_processed", "num_mapped", "percent_mapped", "detected_library_type", "frag_length_mean", "frag_length_sd", "salmon_version", "fastq_pairs"];

/// Python's `repr(float)`, so a value read from JSON prints as the Python script printed it.
fn py_float(x: f64) -> String {
    if !x.is_finite() {
        return if x.is_nan() {
            "nan".into()
        } else if x > 0.0 {
            "inf".into()
        } else {
            "-inf".into()
        };
    }
    let (mantissa, exponent) = format!("{x:e}").split_once('e').map(|(m, e)| (m.to_string(), e.parse::<i32>().unwrap_or(0))).unwrap();
    if (-4..16).contains(&exponent) {
        let plain = format!("{x}");
        if plain.contains('.') { plain } else { format!("{plain}.0") }
    } else {
        format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs())
    }
}

/// A metadata value as `csv.DictWriter` wrote it: missing or null is empty.
fn cell(meta: &Value, key: &str) -> String {
    match &meta[key] {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) if n.is_f64() => py_float(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}

fn read_meta(sample: &str, quant_dir: &Path) -> Result<Value> {
    let path = quant_dir.join("aux_info").join("meta_info.json");
    if !path.is_file() {
        bail!("missing Salmon meta_info.json for sample '{sample}': {}", path.display());
    }
    let bytes = fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| anyhow::anyhow!("malformed Salmon meta_info.json for sample '{sample}': {}: {e}", path.display()))
}

/// Number of FASTQ pairs per sample in the normalized samplesheet.
fn read_fastq_pairs(path: &Path) -> Result<BTreeMap<String, usize>> {
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_path(path).with_context(|| format!("cannot read {}", path.display()))?;
    let column = reader.headers()?.iter().position(|h| h == "sample").ok_or_else(|| anyhow::anyhow!("'sample'"))?;
    let mut counts = BTreeMap::new();
    for record in reader.records() {
        *counts.entry(record?.get(column).unwrap_or("").to_string()).or_insert(0) += 1;
    }
    if counts.is_empty() {
        bail!("normalized samplesheet is empty: {}", path.display());
    }
    Ok(counts)
}

/// `sample -> column -> value` of a tab-separated table with a `sample` column.
fn read_summary(path: &Path) -> Result<BTreeMap<String, BTreeMap<String, String>>> {
    let mut reader = csv::ReaderBuilder::new().delimiter(b'\t').flexible(true).from_path(path).with_context(|| format!("cannot read {}", path.display()))?;
    let header: Vec<String> = reader.headers()?.iter().map(String::from).collect();
    let column = header.iter().position(|h| h == "sample").ok_or_else(|| anyhow::anyhow!("'sample'"))?;
    let mut rows = BTreeMap::new();
    for record in reader.records() {
        let record = record?;
        let row = header.iter().zip(record.iter()).map(|(h, v)| (h.clone(), v.to_string())).collect();
        rows.insert(record.get(column).unwrap_or("").to_string(), row);
    }
    Ok(rows)
}

fn column<'a>(row: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    row.get(name).map(String::as_str).ok_or_else(|| anyhow::anyhow!("'{name}'"))
}

/// Write `out_tsv` and `out_json`. `quant_dirs` are matched to samples by directory name.
pub fn export_metrics(samplesheet: &Path, quant_dirs: &[PathBuf], summary: &Path, out_tsv: &Path, out_json: &Path) -> Result<()> {
    let fastq_pairs = read_fastq_pairs(samplesheet)?;
    let dirs: BTreeMap<String, &PathBuf> =
        quant_dirs.iter().map(|p| (p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), p)).collect();
    let missing: Vec<&str> = fastq_pairs.keys().filter(|s| !dirs.contains_key(*s)).map(String::as_str).collect();
    let extra: Vec<&str> = dirs.keys().filter(|s| !fastq_pairs.contains_key(*s)).map(String::as_str).collect();
    if !missing.is_empty() || !extra.is_empty() {
        let mut details = Vec::new();
        if !missing.is_empty() {
            details.push(format!("missing quantification directory for: {}", missing.join(", ")));
        }
        if !extra.is_empty() {
            details.push(format!("unexpected quantification directory for: {}", extra.join(", ")));
        }
        bail!("{}", details.join("; "));
    }

    let mut writer = csv::WriterBuilder::new().delimiter(b'\t').terminator(csv::Terminator::Any(b'\n')).from_writer(Vec::new());
    writer.write_record(FIELDS)?;
    for (sample, pairs) in &fastq_pairs {
        let meta = read_meta(sample, dirs[sample])?;
        for key in ["num_processed", "num_mapped"] {
            if !(meta[key].is_number() || meta[key].is_boolean()) {
                bail!("sample '{sample}' is missing native Salmon field '{key}'");
            }
        }
        let mut record = vec![sample.clone()];
        record.extend(FIELDS[1..8].iter().map(|key| cell(&meta, key)));
        record.push(pairs.to_string());
        writer.write_record(&record)?;
    }
    let tsv = writer.into_inner().map_err(|e| anyhow::anyhow!("{e}"))?;

    let summary = read_summary(summary)?;
    let absent: Vec<&str> = fastq_pairs.keys().filter(|s| !summary.contains_key(*s)).map(String::as_str).collect();
    if !absent.is_empty() {
        bail!("sample summary missing sample(s): {}", absent.join(", "));
    }
    let mut data = serde_json::Map::new();
    for sample in fastq_pairs.keys() {
        let row = &summary[sample];
        let text = column(row, "total_estimated_fragments")?;
        let library: f64 = text.trim().parse().map_err(|_| anyhow::anyhow!("could not convert string to float: '{text}'"))?;
        let text = column(row, "genes_with_estimated_count_gt_0")?;
        let genes: i64 = text.trim().parse().map_err(|_| anyhow::anyhow!("invalid literal for int() with base 10: '{text}'"))?;
        let library = serde_json::Number::from_f64(library).ok_or_else(|| anyhow::anyhow!("non-finite estimated library for sample '{sample}'"))?;
        data.insert(sample.clone(), json!({ "estimated_library": library, "detected_genes": genes }));
    }
    let report = json!({
        "id": "sns_rna_qc", "section_name": "Pipeline RNA QC", "plot_type": "generalstats",
        "headers": [
            {"estimated_library": {"title": "Estimated library", "description": "Sum of tximport estimated counts", "format": "{:,.3f}"}},
            {"detected_genes": {"title": "Detected genes", "description": "Genes with estimated count greater than zero", "format": "{:,.0f}"}},
        ],
        "data": data,
    });
    fs::write(out_tsv, tsv)?;
    fs::write(out_json, serde_json::to_string_pretty(&report)? + "\n")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::py_float;

    #[test]
    fn float_repr_matches_python() {
        let cases = [
            (90.0, "90.0"),
            (0.1, "0.1"),
            (250.5, "250.5"),
            (1e-5, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (0.0001, "0.0001"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.25e20, "1.25e+20"),
            (-0.0, "-0.0"),
            (123456789.123, "123456789.123"),
        ];
        for (x, expected) in cases {
            assert_eq!(py_float(x), expected, "{x:e}");
        }
    }
}
