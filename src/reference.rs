//! Reference preparation: GENCODE download, decoy-aware gentrome and the immutable Salmon index cache.
//!
//! A cache entry is `<cache_dir>/<key>/{salmon_index, decoys.txt, annotation.gtf.gz,
//! reference_manifest.json}`. The key is the SHA-256 of the [`Identity`] (inputs, Salmon version,
//! k and flags), so anything that changes the index creates a new entry. Entries are built in a
//! temporary sibling directory and renamed into place; an existing entry is never overwritten.
//! `gentrome.fa` (transcripts + genome, several GB) exists only while Salmon builds the index.
//! Its SHA-256 is recorded in the manifest so the index stays auditable after deletion.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use flate2::read::MultiGzDecoder;
use md5::Md5;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const DEFAULT_BASE_URL: &str = "https://ftp.ebi.ac.uk/pub/databases/gencode/Gencode_human/release_{release}";
/// A transfer that delivers no bytes for this long fails.
pub const DEFAULT_STALL_TIMEOUT: Duration = Duration::from_secs(60);
const MEMO_FILE: &str = ".sha256-memo.json";
const INDEX_FILES: [&str; 7] = ["index.ctab", "index.ectab", "index.refinfo", "index.ssi", "refseq.bin", "refseq_offsets.json", "info.json"];

/// Everything that determines the index. Field order is the serialization order and so the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub schema: u32,
    pub gencode_release: u32,
    pub genome_patch: u32,
    pub salmon_version: String,
    pub salmon_k: u32,
    pub index_options: String,
    pub transcript_sha256: String,
    pub genome_sha256: String,
    pub gtf_sha256: String,
}

impl Identity {
    pub fn key(&self) -> String {
        hex(Sha256::digest(serde_json::to_vec(self).expect("identity serializes")))
    }

    pub fn index_key(&self) -> String {
        let index_identity = (
            self.schema,
            self.gencode_release,
            self.genome_patch,
            &self.salmon_version,
            self.salmon_k,
            &self.index_options,
            &self.transcript_sha256,
            &self.genome_sha256,
        );
        hex(Sha256::digest(serde_json::to_vec(&index_identity).expect("index identity serializes")))
    }
}

/// `reference_manifest.json`: the identity plus facts about the deleted gentrome.
#[derive(Debug, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(flatten)]
    pub identity: Identity,
    pub gentrome_sha256: String,
    pub gentrome_bytes: u64,
    pub num_transcripts: u64,
    pub num_decoys: u64,
    /// Length in bases of the longest decoy; Salmon silently drops decoys shorter than k.
    pub longest_decoy: u64,
}

pub struct IndexOptions {
    pub reference_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub gencode_release: u32,
    pub genome_patch: u32,
    pub salmon_k: u32,
    pub threads: usize,
    pub salmon: PathBuf,
    pub download: bool,
    /// May contain `{release}`.
    pub base_url: String,
    pub stall_timeout: Duration,
}

#[derive(Debug)]
pub struct IndexOutcome {
    pub key: String,
    pub index_key: String,
    pub cache_dir: PathBuf,
    pub reused: bool,
    pub index_reused: bool,
    /// Reference files whose SHA-256 was computed (not served from the memo).
    pub hashed_files: usize,
}

impl IndexOutcome {
    pub(crate) fn matches_legacy_key(&self, key: &str) -> bool {
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return false;
        }
        if key == self.key {
            return true;
        }

        let Some(dir) = self.cache_dir.parent().map(|parent| parent.join(key)) else {
            return false;
        };
        let Some(manifest) = fs::read(dir.join("reference_manifest.json")).ok().and_then(|bytes| serde_json::from_slice::<Manifest>(&bytes).ok()) else {
            return false;
        };
        manifest.identity.key() == key && manifest.identity.index_key() == self.index_key && check_cache(&dir, &manifest.identity).is_some()
    }
}
pub(crate) fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// `[transcripts, genome, gtf]` file names for a GENCODE release.
pub fn reference_names(release: u32, patch: u32) -> [String; 3] {
    [
        format!("gencode.v{release}.transcripts.fa.gz"),
        format!("GRCh38.p{patch}.genome.fa.gz"),
        format!("gencode.v{release}.chr_patch_hapl_scaff.annotation.gtf.gz"),
    ]
}

pub(crate) fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let (mut sha, mut buf) = (Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex(sha.finalize())),
            n => sha.update(&buf[..n]),
        }
    }
}

fn is_nonempty_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

// ── Download ────────────────────────────────────────────────────────────────────────────────

fn agent() -> ureq::Agent {
    // ureq's body timeout is a total budget that is not restarted per read, so it would cap the
    // ~1 GB genome download. Stalls are caught by `pump` instead.
    ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(60))).timeout_recv_response(Some(Duration::from_secs(60))).build().into()
}

/// Download missing reference files, verifying each against the release's `MD5SUMS`.
pub fn download_reference(dir: &Path, release: u32, patch: u32, base_url: &str, stall: Duration) -> Result<Vec<String>> {
    fs::create_dir_all(dir)?;
    let base = base_url.replace("{release}", &release.to_string());
    let base = base.trim_end_matches('/');
    let agent = agent();
    let mut sums = Vec::new();
    let body = agent.get(&format!("{base}/MD5SUMS")).call()?.into_body().into_with_config().limit(16 << 20).reader();
    pump(body, stall, |chunk| {
        sums.extend_from_slice(chunk);
        Ok(())
    })?;
    let sums = String::from_utf8(sums).context("MD5SUMS is not UTF-8")?;
    let mut checksums = BTreeMap::new();
    for line in sums.lines() {
        let mut fields = line.split_whitespace();
        if let (Some(md5), Some(name)) = (fields.next(), fields.next()) {
            checksums.insert(name.trim_start_matches('*').to_string(), md5.to_lowercase());
        }
    }
    let names = reference_names(release, patch);
    let missing: Vec<&str> = names.iter().filter(|n| !checksums.contains_key(*n)).map(String::as_str).collect();
    if !missing.is_empty() {
        bail!("MD5SUMS has no entries for: {}", missing.join(", "));
    }
    let mut messages = Vec::new();
    for name in &names {
        let target = dir.join(name);
        if is_nonempty_file(&target) {
            messages.push(format!("Using existing {}", target.display()));
            continue;
        }
        if target.exists() {
            bail!("refusing to replace existing invalid reference: {}", target.display());
        }
        let part = dir.join(format!("{name}.part"));
        let result = fetch(&agent, &format!("{base}/{name}"), &part, &checksums[name], stall);
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result?;
        fs::rename(&part, &target)?;
        messages.push(format!("Downloaded and verified {}", target.display()));
    }
    Ok(messages)
}

/// Feed `reader` to `sink`, failing when no data arrives for `stall`. A helper thread does the
/// blocking reads; if it hangs on a dead connection it is abandoned and ends with the process.
fn pump(mut reader: impl Read + Send + 'static, stall: Duration, mut sink: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel::<io::Result<Vec<u8>>>(4);
    thread::spawn(move || {
        loop {
            let mut buf = vec![0u8; 256 << 10];
            match reader.read(&mut buf) {
                Ok(0) => break, // dropping `tx` signals end of stream
                Ok(n) => {
                    buf.truncate(n);
                    if tx.send(Ok(buf)).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    break;
                }
            }
        }
    });
    loop {
        match rx.recv_timeout(stall) {
            Ok(chunk) => sink(&chunk?)?,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => bail!("download stalled: no data received for {stall:?}"),
        }
    }
}

fn fetch(agent: &ureq::Agent, url: &str, part: &Path, expected_md5: &str, stall: Duration) -> Result<()> {
    let reader = agent.get(url).call()?.into_body().into_with_config().limit(u64::MAX).reader();
    let mut out = BufWriter::new(File::create(part)?);
    let (mut md5, mut size) = (Md5::new(), 0u64);
    pump(reader, stall, |chunk| {
        md5.update(chunk);
        size += chunk.len() as u64;
        Ok(out.write_all(chunk)?)
    })
    .with_context(|| format!("while downloading {url}"))?;
    out.flush()?;
    let actual = hex(md5.finalize());
    if actual != expected_md5 {
        bail!("MD5 mismatch for {url}: expected {expected_md5}, got {actual}");
    }
    if size == 0 {
        bail!("downloaded file is empty: {url}");
    }
    Ok(())
}

/// Resolve the three input paths, downloading them when allowed.
pub fn ensure_references(opts: &IndexOptions) -> Result<[PathBuf; 3]> {
    let names = reference_names(opts.gencode_release, opts.genome_patch);
    let paths = names.clone().map(|n| opts.reference_dir.join(n));
    let missing: Vec<&PathBuf> = paths.iter().filter(|p| !is_nonempty_file(p)).collect();
    if !missing.is_empty() {
        if !opts.download {
            let list: Vec<String> = missing.iter().map(|p| format!("- {}", p.display())).collect();
            bail!(
                "Reference files are missing or empty under {}:\n{}\n\nObtain the official GENCODE release from \
                 https://www.gencodegenes.org/human/ with the expected file names, or rerun with --download.",
                opts.reference_dir.display(),
                list.join("\n")
            );
        }
        for message in download_reference(&opts.reference_dir, opts.gencode_release, opts.genome_patch, &opts.base_url, opts.stall_timeout)? {
            eprintln!("{message}");
        }
    }
    for path in &paths {
        File::open(path).with_context(|| format!("reference file is unreadable: {}", path.display()))?;
    }
    Ok(paths)
}

// ── Fingerprints ────────────────────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
struct Memo {
    size: u64,
    mtime_ns: u64,
    /// Changed by any write or rename, and cannot be set by `cp -p`/`touch -r`/`rsync -t`.
    ctime_ns: i64,
    dev: u64,
    inode: u64,
    sha256: String,
}

impl Memo {
    fn stat(meta: &fs::Metadata, sha256: String) -> Self {
        Memo {
            size: meta.len(),
            mtime_ns: u64::try_from(meta.mtime() as i128 * 1_000_000_000 + meta.mtime_nsec() as i128).unwrap_or(0),
            ctime_ns: meta.ctime() * 1_000_000_000 + meta.ctime_nsec(),
            dev: meta.dev(),
            inode: meta.ino(),
            sha256,
        }
    }

    fn matches(&self, other: &Memo) -> bool {
        (self.size, self.mtime_ns, self.ctime_ns, self.dev, self.inode) == (other.size, other.mtime_ns, other.ctime_ns, other.dev, other.inode)
    }
}

/// SHA-256 of each file, served from `<cache>/.sha256-memo.json` while (path, size, mtime, ctime,
/// device, inode) match.
/// Returns the digests and how many files had to be hashed. The memo is only a cache: an
/// unreadable, corrupt or older-format memo is rebuilt. ctime and inode catch a file replaced with
/// the same size and mtime. Content changed without any change to those (a clock reset plus a
/// restore of the old ctime) is not detectable without rehashing.
pub fn fingerprints(paths: &[PathBuf; 3], memo_file: &Path) -> Result<([String; 3], usize)> {
    let mut memo: BTreeMap<String, Memo> = fs::read(memo_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut hashed = 0;
    let mut digests = Vec::new();
    for path in paths {
        let key = fs::canonicalize(path)?.to_string_lossy().into_owned();
        let meta = fs::metadata(path)?;
        match memo.get(&key) {
            Some(m) if m.matches(&Memo::stat(&meta, String::new())) => digests.push(m.sha256.clone()),
            _ => {
                let sha256 = sha256_file(path)?;
                memo.insert(key, Memo::stat(&meta, sha256.clone()));
                digests.push(sha256);
                hashed += 1;
            }
        }
    }
    if hashed > 0 {
        // A unique name: PIDs repeat across the nodes that share a cache directory.
        let mut tmp = tempfile::Builder::new().prefix(".sha256-memo.").tempfile_in(memo_file.parent().unwrap_or(Path::new(".")))?;
        tmp.write_all(&serde_json::to_vec_pretty(&memo)?)?;
        tmp.persist(memo_file)?;
    }
    let [a, b, c] = <[String; 3]>::try_from(digests).expect("three paths");
    Ok(([a, b, c], hashed))
}

// ── Gentrome ────────────────────────────────────────────────────────────────────────────────

struct HashingWriter<W> {
    inner: W,
    sha: Sha256,
    bytes: u64,
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.sha.update(&buf[..n]);
        self.bytes += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Stream a gzipped FASTA into `out`, returning each record's ID (header up to the first
/// whitespace, as `seqkit seq --name --only-id`) and sequence length. Fails on a duplicate ID
/// across `seen`.
/// A missing final newline is added so the next file's first header starts on its own line.
fn append_fasta(src: &Path, out: &mut impl Write, seen: &mut HashSet<Vec<u8>>) -> Result<Vec<(Vec<u8>, u64)>> {
    let mut reader = BufReader::new(MultiGzDecoder::new(File::open(src)?));
    let (mut line, mut ids, mut last_byte) = (Vec::new(), Vec::new(), b'\n');
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        last_byte = line[line.len() - 1];
        if let Some(header) = line.strip_prefix(b">") {
            let id = header.split(|b| b.is_ascii_whitespace()).next().unwrap_or_default();
            if id.is_empty() {
                bail!("{}: FASTA record with an empty identifier", src.display());
            }
            if !seen.insert(id.to_vec()) {
                bail!("Duplicate FASTA identifier: {}", String::from_utf8_lossy(id));
            }
            ids.push((id.to_vec(), 0));
        } else if ids.is_empty() && !line.iter().all(u8::is_ascii_whitespace) {
            bail!("{} is not FASTA: sequence before the first header", src.display());
        } else if let Some((_, len)) = ids.last_mut() {
            *len += line.iter().filter(|b| !b.is_ascii_whitespace()).count() as u64;
        }
        out.write_all(&line)?;
    }
    if ids.is_empty() {
        bail!("{} contains no FASTA records", src.display());
    }
    if last_byte != b'\n' {
        out.write_all(b"\n")?;
    }
    Ok(ids)
}

/// Write `gentrome.fa` (transcripts then genome) and `decoys.txt` (genome IDs) into `dir`.
fn build_gentrome(paths: &[PathBuf; 3], dir: &Path) -> Result<(String, u64, u64, u64, u64)> {
    let mut out = HashingWriter { inner: BufWriter::new(File::create(dir.join("gentrome.fa"))?), sha: Sha256::new(), bytes: 0 };
    let mut seen = HashSet::new();
    let transcripts = append_fasta(&paths[0], &mut out, &mut seen)?;
    let decoys = append_fasta(&paths[1], &mut out, &mut seen)?;
    out.flush()?;
    let mut list = BufWriter::new(File::create(dir.join("decoys.txt"))?);
    for (id, _) in &decoys {
        list.write_all(id)?;
        list.write_all(b"\n")?;
    }
    list.flush()?;
    let longest = decoys.iter().map(|(_, len)| *len).max().unwrap_or(0);
    Ok((hex(out.sha.finalize()), out.bytes, transcripts.len() as u64, decoys.len() as u64, longest))
}

// ── Salmon and cache ────────────────────────────────────────────────────────────────────────

/// Last word of the first non-empty line of `salmon --version`.
pub fn salmon_version(salmon: &Path) -> Result<String> {
    let out = Command::new(salmon).arg("--version").output().with_context(|| format!("cannot run '{} --version'", salmon.display()))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    salmon_version_from_text(&text, salmon)
}

fn salmon_version_from_text(text: &str, salmon: &Path) -> Result<String> {
    text.lines().find_map(|l| l.split_whitespace().last()).map(str::to_string).ok_or_else(|| anyhow!("'{} --version' printed nothing", salmon.display()))
}

fn text(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// A usable entry, or `None`. `gentrome.fa` is deliberately not required.
pub fn check_cache(dir: &Path, expected: &Identity) -> Option<Manifest> {
    let index = dir.join("salmon_index");
    let complete = ["reference_manifest.json", "decoys.txt", "annotation.gtf.gz"].iter().all(|n| is_nonempty_file(&dir.join(n)))
        && INDEX_FILES.iter().all(|n| is_nonempty_file(&index.join(n)));
    if !complete {
        return None;
    }
    let manifest: Manifest = serde_json::from_slice(&fs::read(dir.join("reference_manifest.json")).ok()?).ok()?;
    let info: Value = serde_json::from_slice(&fs::read(index.join("info.json")).ok()?).ok()?;
    let positive = |key: &str| info[key].as_u64().is_some_and(|n| n > 0);
    // Salmon 2.13.0 silently drops decoys shorter than k (a 30 bp decoy at k=31 is gone, a 31 bp one
    // is kept), so the repository's tiny fixtures yield `num_decoys: 0`. Real genomes cannot, hence:
    // it never reports more decoys than were supplied, and at least one when a usable one was.
    let decoys_ok = info["num_decoys"].as_u64().is_some_and(|n| n <= manifest.num_decoys && (n > 0 || manifest.longest_decoy < u64::from(expected.salmon_k)));
    (manifest.identity == *expected
        && text(&info["salmon_version"]) == expected.salmon_version
        && text(&info["k"]) == expected.salmon_k.to_string()
        && info["has_ec_table"] == Value::Bool(true)
        && positive("num_refs")
        && decoys_ok)
        .then_some(manifest)
}

fn incomplete_entry(dir: &Path) -> String {
    format!(
        "cache entry {} exists but is incomplete or does not match this build. Entries are immutable and are \
         never overwritten: delete that directory to rebuild it.",
        dir.display()
    )
}

/// Run a tool with stdout and stderr captured in `log_path`; the last lines of the log are in the error.
pub fn run_logged(cmd: &mut Command, log_path: &Path) -> Result<()> {
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let log = File::create(log_path)?;
    cmd.stdout(log.try_clone()?).stderr(log);
    let program = cmd.get_program().to_string_lossy().into_owned();
    let status = cmd.status().with_context(|| format!("cannot run '{program}'"))?;
    if !status.success() {
        let text = fs::read_to_string(log_path).unwrap_or_default();
        let tail: Vec<&str> = text.lines().rev().take(15).collect::<Vec<_>>().into_iter().rev().collect();
        bail!("'{program}' failed ({status}); see {}\n{}", log_path.display(), tail.join("\n"));
    }
    Ok(())
}

fn link_or_copy(from: &Path, to: &Path) -> Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => Ok(()),
        Err(_) => fs::copy(from, to).map(|_| ()).with_context(|| format!("cannot copy {} to {}", from.display(), to.display())),
    }
}

fn reuse_index(opts: &IndexOptions, paths: &[PathBuf; 3], identity: &Identity, key: &str) -> Result<bool> {
    let index_key = identity.index_key();
    for entry in fs::read_dir(&opts.cache_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || entry.file_name() == key {
            continue;
        }
        let source = entry.path();
        let Some(manifest) = (|| {
            let manifest: Manifest = serde_json::from_slice(&fs::read(source.join("reference_manifest.json")).ok()?).ok()?;
            (manifest.identity.index_key() == index_key && check_cache(&source, &manifest.identity).is_some()).then_some(manifest)
        })() else {
            continue;
        };

        let tmp = tempfile::Builder::new().prefix(&format!(".{key}.")).tempdir_in(&opts.cache_dir)?;
        let dir = tmp.path();
        fs::create_dir(dir.join("salmon_index"))?;
        for name in INDEX_FILES {
            link_or_copy(&source.join("salmon_index").join(name), &dir.join("salmon_index").join(name))?;
        }
        link_or_copy(&source.join("decoys.txt"), &dir.join("decoys.txt"))?;
        let source_log = source.join("salmon_index.log");
        match fs::symlink_metadata(&source_log) {
            Ok(_) => link_or_copy(&source_log, &dir.join("salmon_index.log"))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).with_context(|| format!("cannot inspect {}", source_log.display())),
        }
        fs::copy(&paths[2], dir.join("annotation.gtf.gz"))?;
        let manifest = Manifest { identity: identity.clone(), ..manifest };
        fs::write(dir.join("reference_manifest.json"), serde_json::to_vec_pretty(&manifest)?)?;
        if check_cache(dir, identity).is_none() {
            bail!("reused Salmon index failed validation");
        }
        let target = opts.cache_dir.join(key);
        if target.exists() {
            if check_cache(&target, identity).is_some() {
                return Ok(true);
            }
            bail!("{}", incomplete_entry(&target));
        }
        if let Err(error) = fs::rename(dir, &target) {
            if check_cache(&target, identity).is_some() {
                return Ok(true);
            }
            return Err(error).with_context(|| format!("cannot publish {}", target.display()));
        }
        let _ = tmp.keep();
        return Ok(true);
    }
    Ok(false)
}

fn build(opts: &IndexOptions, paths: &[PathBuf; 3], identity: &Identity, key: &str) -> Result<()> {
    fs::create_dir_all(&opts.cache_dir)?;
    let target = opts.cache_dir.join(key);
    let tmp = tempfile::Builder::new().prefix(&format!(".{key}.")).tempdir_in(&opts.cache_dir)?;
    let dir = tmp.path();

    let (gentrome_sha256, gentrome_bytes, num_transcripts, num_decoys, longest_decoy) = build_gentrome(paths, dir)?;
    // Salmon's output goes to a log that moves into the entry; on failure it stays next to the cache entries.
    let log = opts.cache_dir.join(format!(".{key}.index.log"));
    let mut cmd = Command::new(&opts.salmon);
    cmd.args(["index", "-t"]).arg(dir.join("gentrome.fa")).arg("-d").arg(dir.join("decoys.txt")).arg("-i").arg(dir.join("salmon_index")).args([
        "-k",
        &opts.salmon_k.to_string(),
        "--gencode",
        "--threads",
        &opts.threads.to_string(),
    ]);
    eprintln!("Building Salmon index for reference cache {key}");
    run_logged(&mut cmd, &log)?;
    fs::rename(&log, dir.join("salmon_index.log"))?;
    fs::remove_file(dir.join("gentrome.fa"))?;
    fs::copy(&paths[2], dir.join("annotation.gtf.gz"))?;
    let manifest = Manifest { identity: identity.clone(), gentrome_sha256, gentrome_bytes, num_transcripts, num_decoys, longest_decoy };
    fs::write(dir.join("reference_manifest.json"), serde_json::to_vec_pretty(&manifest)?)?;
    if check_cache(dir, identity).is_none() {
        bail!("salmon index output failed validation (see the required files and info.json fields in check_cache)");
    }
    // `rename` onto a non-empty directory fails, so a concurrent or earlier entry is never replaced.
    if target.exists() {
        bail!("{}", incomplete_entry(&target));
    }
    fs::rename(dir, &target).with_context(|| format!("cannot publish {}", target.display()))?;
    let _ = tmp.keep();
    Ok(())
}

/// Ensure an immutable index for these inputs exists, building it when absent.
/// The cache identity of the reference files in `paths` for these options, and how many files were hashed.
fn identity_of(opts: &IndexOptions, paths: &[PathBuf; 3], probe_text: Option<&str>) -> Result<(Identity, usize)> {
    let salmon_version = probe_text.map(|text| salmon_version_from_text(text, &opts.salmon)).unwrap_or_else(|| salmon_version(&opts.salmon))?;
    let ([transcript_sha256, genome_sha256, gtf_sha256], hashed_files) = fingerprints(paths, &opts.cache_dir.join(MEMO_FILE))?;
    let identity = Identity {
        schema: 1,
        gencode_release: opts.gencode_release,
        genome_patch: opts.genome_patch,
        salmon_version,
        salmon_k: opts.salmon_k,
        index_options: "--gencode".into(),
        transcript_sha256,
        genome_sha256,
        gtf_sha256,
    };
    Ok((identity, hashed_files))
}

pub fn index(opts: &IndexOptions) -> Result<IndexOutcome> {
    index_with_probe(opts, None)
}

pub(crate) fn index_with_probe(opts: &IndexOptions, probe_text: Option<&str>) -> Result<IndexOutcome> {
    if !(1..=31).contains(&opts.salmon_k) || opts.salmon_k.is_multiple_of(2) {
        bail!("salmon k must be an odd integer from 1 to 31");
    }
    let paths = ensure_references(opts)?;
    fs::create_dir_all(&opts.cache_dir)?;
    let (identity, hashed_files) = identity_of(opts, &paths, probe_text)?;
    let key = identity.key();
    let index_key = identity.index_key();
    let cache_dir = opts.cache_dir.join(&key);
    let mut reused = check_cache(&cache_dir, &identity).is_some();
    let mut index_reused = true;
    if !reused {
        // Keep the lock file: removing it could let waiters lock different inodes.
        let lock_path = opts.cache_dir.join(format!(".{index_key}.lock"));
        let lock = File::options().write(true).create(true).truncate(false).open(&lock_path)?;
        lock.lock().with_context(|| format!("cannot lock {}", lock_path.display()))?;

        reused = check_cache(&cache_dir, &identity).is_some();
        if !reused {
            // Fail before the (hours-long) build, not after it.
            if cache_dir.exists() {
                bail!("{}", incomplete_entry(&cache_dir));
            }
            index_reused = reuse_index(opts, &paths, &identity, &key)?;
            if !index_reused {
                build(opts, &paths, &identity, &key)?;
            }
        }
    }
    Ok(IndexOutcome { key, index_key, cache_dir, reused, index_reused, hashed_files })
}

/// The existing cache entry for these options. It never downloads and never builds: the array tasks
/// of `sns slurm` must not start N concurrent multi-hour builds because the index job failed.
pub fn locate(opts: &IndexOptions) -> Result<IndexOutcome> {
    locate_with_probe(opts, None)
}

pub(crate) fn locate_with_probe(opts: &IndexOptions, probe_text: Option<&str>) -> Result<IndexOutcome> {
    let paths = reference_names(opts.gencode_release, opts.genome_patch).map(|n| opts.reference_dir.join(n));
    if let Some(missing) = paths.iter().find(|p| !is_nonempty_file(p)) {
        bail!("reference file is missing or empty: {}; run `sns index` first", missing.display());
    }
    if !opts.cache_dir.is_dir() {
        bail!("no index cache at {}; run `sns index` first", opts.cache_dir.display());
    }
    let (identity, hashed_files) = identity_of(opts, &paths, probe_text)?;
    let key = identity.key();
    let cache_dir = opts.cache_dir.join(&key);
    if check_cache(&cache_dir, &identity).is_none() {
        bail!("no usable Salmon index {key} in {}; run `sns index` with the same options first", opts.cache_dir.display());
    }
    Ok(IndexOutcome { index_key: identity.index_key(), key, cache_dir, reused: true, index_reused: true, hashed_files })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn salmon_identity_uses_legacy_first_line_last_word_parsing() {
        let salmon = Path::new("salmon");
        assert_eq!(salmon_version_from_text("salmon 2.13.0\nbuild 999\n", salmon).unwrap(), "2.13.0");
        assert_eq!(salmon_version_from_text("salmon alpha\nbeta\n", salmon).unwrap(), "alpha");
        assert_eq!(salmon_version_from_text(concat!("salmon alpha", "beta\n"), salmon).unwrap(), "alphabeta");
        assert_eq!(salmon_version_from_text("salmon alpha", salmon).unwrap(), "alpha");
    }

    fn identity(gtf_sha256: &str, transcript_sha256: &str) -> Identity {
        Identity {
            schema: 1,
            gencode_release: 50,
            genome_patch: 14,
            salmon_version: "1.10.3".into(),
            salmon_k: 31,
            index_options: "--gencode".into(),
            transcript_sha256: transcript_sha256.into(),
            genome_sha256: "genome".into(),
            gtf_sha256: gtf_sha256.into(),
        }
    }

    fn write_cache(dir: &Path, identity: &Identity) {
        let index = dir.join("salmon_index");
        fs::create_dir_all(&index).unwrap();
        for name in INDEX_FILES {
            let contents =
                if name == "info.json" { r#"{"salmon_version":"1.10.3","k":31,"has_ec_table":true,"num_refs":1,"num_decoys":1}"# } else { "complete" };
            fs::write(index.join(name), contents).unwrap();
        }
        fs::write(dir.join("decoys.txt"), "chr1\n").unwrap();
        fs::write(dir.join("annotation.gtf.gz"), "gtf").unwrap();
        let manifest =
            Manifest { identity: identity.clone(), gentrome_sha256: String::new(), gentrome_bytes: 0, num_transcripts: 1, num_decoys: 1, longest_decoy: 31 };
        fs::write(dir.join("reference_manifest.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
    }

    #[test]
    fn legacy_key_requires_a_complete_sibling_with_matching_index_identity() {
        let root = tempfile::tempdir().unwrap();
        let current = identity("current-gtf", "transcripts");
        let outcome = IndexOutcome {
            key: current.key(),
            index_key: current.index_key(),
            cache_dir: root.path().join(current.key()),
            reused: true,
            index_reused: true,
            hashed_files: 0,
        };

        assert!(outcome.matches_legacy_key(&outcome.key));

        let legacy = identity("legacy-gtf", "transcripts");
        let legacy_key = legacy.key();
        let legacy_dir = root.path().join(&legacy_key);
        write_cache(&legacy_dir, &legacy);
        assert!(outcome.matches_legacy_key(&legacy_key));

        fs::remove_file(legacy_dir.join("salmon_index/index.ssi")).unwrap();
        assert!(!outcome.matches_legacy_key(&legacy_key));
        assert!(!outcome.matches_legacy_key("../outside"));
        assert!(!outcome.matches_legacy_key(&"a".repeat(63)));
    }

    #[test]
    fn legacy_key_rejects_mismatched_manifest_keys() {
        let root = tempfile::tempdir().unwrap();
        let current = identity("current-gtf", "transcripts");
        let outcome = IndexOutcome {
            key: current.key(),
            index_key: current.index_key(),
            cache_dir: root.path().join(current.key()),
            reused: true,
            index_reused: true,
            hashed_files: 0,
        };

        let legacy = identity("legacy-gtf", "transcripts");
        let wrong_key = "b".repeat(64);
        write_cache(&root.path().join(&wrong_key), &legacy);
        assert_ne!(legacy.key(), wrong_key);
        assert!(!outcome.matches_legacy_key(&wrong_key));

        let wrong_index = identity("other-gtf", "other-transcripts");
        let wrong_index_key = wrong_index.key();
        write_cache(&root.path().join(&wrong_index_key), &wrong_index);
        assert!(!outcome.matches_legacy_key(&wrong_index_key));
    }
}
