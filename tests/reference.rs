//! `sns index`: decoy reference, immutable cache, hash memo and download, with a stub Salmon.

mod common;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Barrier, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use flate2::{Compression, write::GzEncoder};
use sha2::{Digest, Sha256};
use sns::reference::{IndexOptions, Manifest, download_reference, fingerprints, index, reference_names};
use tempfile::{TempDir, tempdir};

fn gz(path: &Path, content: &str) {
    let mut encoder = GzEncoder::new(File::create(path).unwrap(), Compression::default());
    encoder.write_all(content.as_bytes()).unwrap();
    encoder.finish().unwrap();
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

const SALMON_STUB: &str = r#"#!/bin/sh
echo "$@" >> "$0.log"
if [ "$1" = "--version" ]; then echo "salmon @VERSION@"; exit 0; fi
test -e "$0.fail" && { echo "boom: stub salmon index failure" >&2; exit 2; }
test ! -e "$0.slow" || sleep 0.3
while [ $# -gt 0 ]; do case "$1" in -t) t=$2; shift;; -i) i=$2; shift;; -k) k=$2; shift;; esac; shift; done
test -s "$t" || { echo "gentrome missing" >&2; exit 1; }
cp "$t" "$0.gentrome"
echo "indexed 1 references (k=$k)"
mkdir -p "$i"
for n in index.ctab index.ectab index.refinfo index.ssi refseq.bin refseq_offsets.json; do echo stub > "$i/$n"; done
printf '{"salmon_version":"@VERSION@","k":%s,"has_ec_table":true,"num_refs":1,"num_decoys":1}' "$k" > "$i/info.json"
"#;

/// A fake `salmon`: prints a version, logs argv next to itself, keeps the gentrome it was given
/// and writes the index files that `check_cache` requires.
///
/// Executables are written once per process, before any test thread can fork; a script that is
/// still open for writing when another thread forks fails to exec with ETXTBSY. Each test gets a
/// symlink, so `$0` (and with it the log) is private to the test. Every test must call this
/// before running any command.
fn stub_salmon(dir: &Path, version: &str) -> PathBuf {
    static SHARED: OnceLock<PathBuf> = OnceLock::new();
    let shared = SHARED.get_or_init(|| {
        let shared = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("salmon-stubs");
        fs::create_dir_all(&shared).unwrap();
        for version in ["1.10.3", "1.11.0"] {
            let path = shared.join(format!("salmon-{version}"));
            let _ = fs::remove_file(&path);
            fs::write(&path, SALMON_STUB.replace("@VERSION@", version)).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        shared
    });
    let link = dir.join("salmon");
    symlink(shared.join(format!("salmon-{version}")), &link).unwrap();
    link
}

fn salmon_calls(salmon: &Path) -> Vec<String> {
    fs::read_to_string(format!("{}.log", salmon.display())).unwrap_or_default().lines().map(String::from).collect()
}

const STALL: Duration = Duration::from_secs(60);
const TRANSCRIPTS: &str = ">ENST1.1 gene=A\nACGT\n>ENST2.1\nGGCC"; // no final newline on purpose
const GENOME: &str = ">chr1 assembled\nAAAA\nCCCC\n>chr2\nTTTT\n";

struct World {
    _dir: TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let raw = root.join("raw");
        fs::create_dir(&raw).unwrap();
        let names = reference_names(50, 14);
        gz(&raw.join(&names[0]), TRANSCRIPTS);
        gz(&raw.join(&names[1]), GENOME);
        gz(&raw.join(&names[2]), "chr1\ttest\ttranscript\t1\t4\t.\t+\t.\tgene_id \"G\"; transcript_id \"ENST1.1\";\n");
        Self { _dir: dir, root }
    }

    fn options(&self, salmon: &Path) -> IndexOptions {
        IndexOptions {
            reference_dir: self.root.join("raw"),
            cache_dir: self.root.join("derived"),
            gencode_release: 50,
            genome_patch: 14,
            salmon_k: 31,
            threads: 2,
            salmon: salmon.to_path_buf(),
            download: false,
            base_url: String::new(),
            stall_timeout: Duration::from_secs(60),
        }
    }
}

#[test]
fn builds_decoy_index_deletes_gentrome_and_records_its_hash() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let outcome = index(&world.options(&salmon)).unwrap();
    assert!(!outcome.reused);
    assert_eq!(outcome.hashed_files, 3);

    // Transcripts then genome; the missing newline after `GGCC` must not glue `>chr1` onto it.
    let expected = format!("{TRANSCRIPTS}\n{GENOME}");
    let seen = fs::read_to_string(format!("{}.gentrome", salmon.display())).unwrap();
    assert_eq!(seen, expected);

    let entry = &outcome.cache_dir;
    assert!(!entry.join("gentrome.fa").exists(), "gentrome.fa must be deleted before publishing");
    assert_eq!(fs::read_to_string(entry.join("decoys.txt")).unwrap(), "chr1\nchr2\n");
    assert!(entry.join("annotation.gtf.gz").is_file() && entry.join("salmon_index/info.json").is_file());

    let manifest: Manifest = serde_json::from_slice(&fs::read(entry.join("reference_manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest.gentrome_sha256, sha(expected.as_bytes()));
    assert_eq!((manifest.gentrome_bytes, manifest.num_transcripts, manifest.num_decoys), (expected.len() as u64, 2, 2));
    assert_eq!(manifest.identity.salmon_version, "1.10.3");
    assert_eq!(outcome.key, manifest.identity.key());

    let call = &salmon_calls(&salmon)[1];
    assert!(call.starts_with("index -t ") && call.contains(" -d ") && call.ends_with("-k 31 --gencode --threads 2"), "{call}");
    // No temporary build directory is left behind.
    let leftovers: Vec<_> = fs::read_dir(world.root.join("derived")).unwrap().map(|e| e.unwrap()).filter(|e| e.file_type().unwrap().is_dir()).collect();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
}

#[test]
fn a_failed_build_keeps_salmons_log_and_shows_its_tail() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    fs::write(format!("{}.fail", salmon.display()), "").unwrap();
    let error = format!("{:#}", index(&world.options(&salmon)).unwrap_err());
    assert!(error.contains("boom: stub salmon index failure"), "{error}");
    let logs: Vec<_> =
        fs::read_dir(world.root.join("derived")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.to_string_lossy().ends_with(".index.log")).collect();
    assert_eq!(logs.len(), 1, "{logs:?}");
    assert!(error.contains(&logs[0].display().to_string()) && fs::read_to_string(&logs[0]).unwrap().contains("boom"));
    fs::remove_file(world.root.join("salmon.fail")).unwrap();
    assert!(!index(&world.options(&salmon)).unwrap().reused);
}

#[test]
fn second_run_reuses_the_cache_without_hashing_or_indexing() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let first = index(&world.options(&salmon)).unwrap();
    let second = index(&world.options(&salmon)).unwrap();
    assert!(second.reused);
    assert_eq!((second.hashed_files, &second.key), (0, &first.key));
    assert_eq!(salmon_calls(&salmon).iter().filter(|c| c.starts_with("index")).count(), 1);
}

#[test]
fn gtf_only_change_reuses_valid_index() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let first = index(&world.options(&salmon)).unwrap();
    let gtf = world.root.join("raw").join(&reference_names(50, 14)[2]);
    gz(&gtf, "chr1\ttest\ttranscript\t1\t4\t.\t+\t.\tgene_id \"G2\"; transcript_id \"ENST1.1\";\n");

    let second = index(&world.options(&salmon)).unwrap();

    assert_ne!(second.key, first.key, "full-reference identity includes the GTF");
    assert_eq!(second.index_key, first.index_key);
    assert!(!second.reused && second.index_reused);
    assert!(first.cache_dir.is_dir() && second.cache_dir.is_dir());
    assert_eq!(fs::read(first.cache_dir.join("salmon_index.log")).unwrap(), fs::read(second.cache_dir.join("salmon_index.log")).unwrap());
    let first_manifest: Manifest = serde_json::from_slice(&fs::read(first.cache_dir.join("reference_manifest.json")).unwrap()).unwrap();
    let second_manifest: Manifest = serde_json::from_slice(&fs::read(second.cache_dir.join("reference_manifest.json")).unwrap()).unwrap();
    assert!(sns::reference::check_cache(&first.cache_dir, &first_manifest.identity).is_some());
    assert!(sns::reference::check_cache(&second.cache_dir, &second_manifest.identity).is_some());
    assert_eq!(salmon_calls(&salmon).iter().filter(|c| c.starts_with("index")).count(), 1);
}

#[test]
fn gtf_only_change_reuses_valid_index_without_source_log() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let first = index(&world.options(&salmon)).unwrap();
    fs::remove_file(first.cache_dir.join("salmon_index.log")).unwrap();
    let gtf = world.root.join("raw").join(&reference_names(50, 14)[2]);
    gz(&gtf, "chr1\ttest\ttranscript\t1\t4\t.\t+\t.\tgene_id \"G2\"; transcript_id \"ENST1.1\";\n");

    let second = index(&world.options(&salmon)).unwrap();

    assert_ne!(second.key, first.key, "full-reference identity includes the GTF");
    assert_eq!(second.index_key, first.index_key);
    assert!(!second.reused && second.index_reused);
    assert!(first.cache_dir.is_dir() && second.cache_dir.is_dir());
    assert!(!second.cache_dir.join("salmon_index.log").exists());
    assert_eq!(salmon_calls(&salmon).iter().filter(|c| c.starts_with("index")).count(), 1);
}

#[test]
fn concurrent_cold_calls_build_one_index() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    fs::write(world.root.join("salmon.slow"), "").unwrap();
    let options = world.options(&salmon);
    let barrier = Barrier::new(2);
    let [left, right] = thread::scope(|scope| {
        let callers = [0, 1].map(|_| {
            scope.spawn(|| {
                barrier.wait();
                index(&options)
            })
        });
        callers.map(|caller| caller.join().unwrap())
    });

    assert_eq!(salmon_calls(&salmon).iter().filter(|c| c.starts_with("index")).count(), 1);
    let (left, right) = (left.unwrap(), right.unwrap());
    assert_eq!(left.cache_dir, right.cache_dir);
    assert_ne!(left.reused, right.reused);
}

#[test]
fn concurrent_gtf_only_reuse_accepts_the_published_entry() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let first = index(&world.options(&salmon)).unwrap();
    let gtf = world.root.join("raw").join(&reference_names(50, 14)[2]);
    gz(&gtf, "chr1\ttest\ttranscript\t1\t4\t.\t+\t.\tgene_id \"G2\"; transcript_id \"ENST1.1\";\n");

    let options = world.options(&salmon);
    let paths = reference_names(50, 14).map(|name| options.reference_dir.join(name));
    fingerprints(&paths, &options.cache_dir.join(".sha256-memo.json")).unwrap();
    let barrier = Barrier::new(2);
    let (left, right) = thread::scope(|scope| {
        let left = scope.spawn(|| {
            barrier.wait();
            index(&options)
        });
        let right = scope.spawn(|| {
            barrier.wait();
            index(&options)
        });
        (left.join().unwrap(), right.join().unwrap())
    });
    let (left, right) = (left.unwrap(), right.unwrap());

    assert_eq!(left.key, right.key);
    assert!(left.index_reused && right.index_reused);
    assert!(first.cache_dir.is_dir() && left.cache_dir.is_dir());
    let manifest: Manifest = serde_json::from_slice(&fs::read(left.cache_dir.join("reference_manifest.json")).unwrap()).unwrap();
    assert!(sns::reference::check_cache(&left.cache_dir, &manifest.identity).is_some());
    assert_eq!(salmon_calls(&salmon).iter().filter(|c| c.starts_with("index")).count(), 1);
}

#[test]
fn touched_file_is_rehashed_once_and_same_content_still_hits() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let first = index(&world.options(&salmon)).unwrap();
    let genome = world.root.join("raw").join(&reference_names(50, 14)[1]);
    File::options().write(true).open(&genome).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();
    let second = index(&world.options(&salmon)).unwrap();
    assert_eq!(second.hashed_files, 1);
    assert!(second.reused && second.key == first.key);
}

#[test]
fn changed_input_or_salmon_version_makes_a_new_entry_beside_the_old_one() {
    let world = World::new();
    let first = index(&world.options(&stub_salmon(&world.root, "1.10.3"))).unwrap();
    let other = world.root.join("other");
    fs::create_dir(&other).unwrap();
    let newer = index(&world.options(&stub_salmon(&other, "1.11.0"))).unwrap();
    assert!(!newer.reused && newer.key != first.key);
    assert!(first.cache_dir.is_dir() && newer.cache_dir.is_dir());
}

#[test]
fn duplicate_ids_fail_and_leave_no_cache() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    gz(&world.root.join("raw").join(&reference_names(50, 14)[1]), ">chr1\nAAAA\n>ENST1.1 now a decoy too\nCC\n");
    let error = index(&world.options(&salmon)).unwrap_err().to_string();
    assert!(error.contains("Duplicate FASTA identifier: ENST1.1"), "{error}");
    let entries: Vec<_> = fs::read_dir(world.root.join("derived")).unwrap().map(|e| e.unwrap()).filter(|e| e.file_type().unwrap().is_dir()).collect();
    assert!(entries.is_empty(), "{entries:?}");
    assert!(salmon_calls(&salmon).iter().all(|c| !c.starts_with("index")));
}

#[test]
fn an_incomplete_existing_entry_is_never_overwritten_and_fails_before_building() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let first = index(&world.options(&salmon)).unwrap();
    fs::remove_file(first.cache_dir.join("salmon_index/index.ssi")).unwrap();
    let builds = || salmon_calls(&salmon).iter().filter(|c| c.starts_with("index")).count();
    let before = builds();
    let error = index(&world.options(&salmon)).unwrap_err().to_string();
    assert!(error.contains(&first.cache_dir.display().to_string()), "must name the directory: {error}");
    assert!(error.contains("incomplete") && error.contains("delete that directory to rebuild"), "{error}");
    assert_eq!(builds(), before, "must fail before running salmon index");
    assert!(first.cache_dir.join("salmon_index/index.ctab").is_file(), "existing entry must be untouched");

    // Following the advice works.
    fs::remove_dir_all(&first.cache_dir).unwrap();
    let rebuilt = index(&world.options(&salmon)).unwrap();
    assert!(!rebuilt.reused && rebuilt.key == first.key);
}

/// `cp -p` keeps size and mtime. Overwriting in place keeps the inode (ctime still moves);
/// remove-then-copy gives a new inode. Either way the file must be rehashed.
#[test]
fn memo_notices_a_file_replaced_with_cp_p() {
    let dir = tempdir().unwrap();
    let paths = ["a", "b", "c"].map(|n| dir.path().join(n));
    for path in &paths {
        fs::write(path, "original!").unwrap();
    }
    let memo = dir.path().join("memo.json");
    let (first, hashed) = fingerprints(&paths, &memo).unwrap();
    assert_eq!(hashed, 3);
    assert_eq!(fingerprints(&paths, &memo).unwrap().1, 0);

    let replacement = dir.path().join("replacement");
    for (target, remove_first) in [(&paths[0], false), (&paths[1], true)] {
        fs::write(&replacement, "different").unwrap(); // same 9 bytes
        let mtime = fs::metadata(target).unwrap().modified().unwrap();
        File::options().write(true).open(&replacement).unwrap().set_modified(mtime).unwrap();
        if remove_first {
            fs::remove_file(target).unwrap();
        }
        assert!(Command::new("cp").arg("-p").arg(&replacement).arg(target).status().unwrap().success());
        let meta = fs::metadata(target).unwrap();
        assert_eq!((meta.len(), meta.modified().unwrap()), (9, mtime), "cp -p must preserve size and mtime");
    }
    let (second, hashed) = fingerprints(&paths, &memo).unwrap();
    assert_eq!(hashed, 2, "both replaced files must be rehashed, the untouched one must not");
    assert_ne!(second[0], first[0]);
    assert_eq!(second[0], sha(b"different"));
}

/// Edit `num_decoys` in a published entry's info.json.
fn set_num_decoys(entry: &Path, n: u64) {
    let path = entry.join("salmon_index/info.json");
    let mut info: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    info["num_decoys"] = n.into();
    fs::write(&path, serde_json::to_vec(&info).unwrap()).unwrap();
}

/// Real Salmon 2.13.0 reports `num_decoys: 0` when every decoy is shorter than k.
#[test]
fn zero_decoys_are_accepted_only_when_no_decoy_can_survive() {
    // Default world: decoys are 8 and 4 bases, shorter than k = 31.
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let short = index(&world.options(&salmon)).unwrap();
    set_num_decoys(&short.cache_dir, 0);
    assert!(index(&world.options(&salmon)).unwrap().reused, "num_decoys 0 is real for sub-k decoys");
    set_num_decoys(&short.cache_dir, 3);
    assert!(index(&world.options(&salmon)).unwrap_err().to_string().contains("incomplete"), "more decoys than supplied");

    // A 40-base decoy must survive indexing.
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    gz(&world.root.join("raw").join(&reference_names(50, 14)[1]), &format!(">chr1\n{}\n", "ACGT".repeat(10)));
    let long = index(&world.options(&salmon)).unwrap();
    assert!(index(&world.options(&salmon)).unwrap().reused);
    set_num_decoys(&long.cache_dir, 0);
    assert!(index(&world.options(&salmon)).unwrap_err().to_string().contains("incomplete"), "usable decoy was dropped");
}

#[test]
fn missing_references_are_listed_and_bad_k_is_rejected() {
    let world = World::new();
    let salmon = stub_salmon(&world.root, "1.10.3");
    let mut opts = world.options(&salmon);
    opts.salmon_k = 30;
    assert!(index(&opts).unwrap_err().to_string().contains("odd integer"));
    opts.salmon_k = 31;
    fs::remove_file(opts.reference_dir.join(&reference_names(50, 14)[2])).unwrap();
    let error = index(&opts).unwrap_err().to_string();
    assert!(error.contains("annotation.gtf.gz") && error.contains("--download"), "{error}");
}

/// Serve `routes` on localhost until the test process ends. A path in `stalled` sends its
/// headers and half the body, then goes silent for 30 s.
fn serve(routes: HashMap<String, Vec<u8>>, stalled: &'static [&'static str]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut stream, routes) = (stream.unwrap(), routes.clone());
            thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                let _ = match routes.get(&path) {
                    Some(body) => {
                        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                        if stalled.contains(&path.as_str()) {
                            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body[..body.len() / 2]));
                            thread::sleep(Duration::from_secs(30));
                            Ok(())
                        } else {
                            stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body))
                        }
                    }
                    None => stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
            });
        }
    });
    base
}

fn md5_hex(bytes: &[u8]) -> String {
    use md5::{Digest, Md5};
    Md5::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn download_verifies_md5_and_keeps_existing_files() {
    let names = reference_names(50, 14);
    // 12 MB of incompressible-ish bytes: larger than ureq's default 10 MB body limit.
    let big: Vec<u8> = (0..12_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    let files = [b"transcripts".to_vec(), big, b"gtf".to_vec()];
    let sums: String = names.iter().zip(&files).map(|(n, b)| format!("{}  {n}\n", md5_hex(b))).collect();
    let mut routes: HashMap<String, Vec<u8>> = names.iter().zip(&files).map(|(n, b)| (format!("/{n}"), b.clone())).collect();
    routes.insert("/MD5SUMS".into(), sums.into_bytes());
    let base = serve(routes.clone(), &[]);

    let dir = tempdir().unwrap();
    fs::write(dir.path().join(&names[0]), "already here").unwrap();
    let messages = download_reference(dir.path(), 50, 14, &base, STALL).unwrap();
    assert!(messages[0].starts_with("Using existing") && messages[1].starts_with("Downloaded and verified"));
    assert_eq!(fs::read(dir.path().join(&names[1])).unwrap().len(), 12_000_000);
    assert_eq!(fs::read_to_string(dir.path().join(&names[0])).unwrap(), "already here");

    // A corrupted body fails the checksum and leaves neither the target nor a .part file.
    routes.insert(format!("/{}", names[2]), b"tampered".to_vec());
    let bad = serve(routes, &[]);
    let dir = tempdir().unwrap();
    let error = download_reference(dir.path(), 50, 14, &bad, STALL).unwrap_err().to_string();
    assert!(error.contains("MD5 mismatch"), "{error}");
    assert!(!dir.path().join(&names[2]).exists() && !dir.path().join(format!("{}.part", names[2])).exists());
}

#[test]
fn a_stalled_body_fails_instead_of_hanging_and_leaves_no_partial_file() {
    let names = reference_names(50, 14);
    let files = [vec![b'x'; 100_000], vec![b'y'; 100_000], b"gtf".to_vec()];
    let sums: String = names.iter().zip(&files).map(|(n, b)| format!("{}  {n}\n", md5_hex(b))).collect();
    let mut routes: HashMap<String, Vec<u8>> = names.iter().zip(&files).map(|(n, b)| (format!("/{n}"), b.clone())).collect();
    routes.insert("/MD5SUMS".into(), sums.into_bytes());
    // The second file stalls half-way; the first must download normally.
    let stalled: &'static [&'static str] = Box::leak(vec![Box::leak(format!("/{}", names[1]).into_boxed_str()) as &'static str].into_boxed_slice());
    let base = serve(routes, stalled);

    let dir = tempdir().unwrap();
    let started = Instant::now();
    let error = format!("{:#}", download_reference(dir.path(), 50, 14, &base, Duration::from_millis(1500)).unwrap_err());
    assert!(started.elapsed() < Duration::from_secs(15), "must fail at the stall limit, took {:?}", started.elapsed());
    assert!(error.contains("download stalled") && error.contains(&names[1]), "{error}");
    assert!(dir.path().join(&names[0]).is_file(), "the file before the stall is kept");
    assert!(!dir.path().join(&names[1]).exists() && !dir.path().join(format!("{}.part", names[1])).exists());
}

#[test]
fn cli_builds_from_the_repository_fixtures_then_reuses() {
    let dir = tempdir().unwrap();
    let salmon = stub_salmon(dir.path(), "1.10.3");
    let cache = dir.path().join("derived");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_sns"))
            .args(["index", "--reference-dir", "tests/fixtures/reference/raw", "--cache-dir"])
            .arg(&cache)
            .arg("--salmon")
            .arg(&salmon)
            .output()
            .unwrap()
    };
    let (first, second) = (run(), run());
    let (e1, e2) = (String::from_utf8_lossy(&first.stderr), String::from_utf8_lossy(&second.stderr));
    assert!(
        first.status.success()
            && e1.contains("Building Salmon index for reference cache")
            && e1.contains("Built reference cache")
            && e1.contains("computed for 3 file(s)"),
        "{e1}"
    );
    assert!(second.status.success() && e2.contains("Reusing exact reference cache") && e2.contains("computed for 0 file(s)"), "{e2}");
    assert_eq!(first.stdout, second.stdout);
    let stdout = String::from_utf8(first.stdout.clone()).unwrap();
    assert_eq!(stdout.lines().count(), 1, "stdout must be the cache path alone, got {stdout:?}");
    assert!(!e1.contains("indexed 1 references"), "salmon's output belongs in the log, not on the terminal: {e1}");
    let entry = PathBuf::from(String::from_utf8(first.stdout).unwrap().trim());
    assert!(entry.join("salmon_index/info.json").is_file());
    assert!(fs::read_to_string(entry.join("salmon_index.log")).unwrap().contains("indexed 1 references"));
}
