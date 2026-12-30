//! `sns doctor`: what is installed and what the machine offers, plus the probes `sns run` reuses.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};

use crate::run::Tools;

/// Memory the v0.6 workflow allotted to a full-human `salmon index`; below it, builds may fail.
pub const MIN_INDEX_MEMORY: u64 = 32 << 30;
/// The index build opens many bin files at once; simpleaf recommends a soft limit of at least this.
pub const MIN_OPEN_FILES: u64 = 2048;
pub const R_PACKAGES: [&str; 2] = ["tximport", "data.table"];
const GIB: f64 = (1u64 << 30) as f64;

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The executable a command name or path refers to, searching `PATH` for bare names.
pub fn resolve(tool: &Path) -> Option<PathBuf> {
    if tool.components().count() > 1 {
        return is_executable(tool).then(|| tool.to_path_buf());
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(tool)).find(|c| is_executable(c))
}

/// Every non-empty line of `<tool> --version` (stdout and stderr), joined with ` | `. FastQC-Rust
/// prints the FastQC version first and its own release second, so the first line alone is not enough.
pub fn tool_version(tool: &Path) -> Result<String> {
    tool_version_probe(tool).map(|(_, display)| display)
}

/// Raw output preserves tool-specific parsing; display matches `tool_version`.
pub(crate) fn tool_version_probe(tool: &Path) -> Result<(String, String)> {
    let out = Command::new(tool).arg("--version").output().with_context(|| format!("cannot run '{} --version'", tool.display()))?;
    if !out.status.success() {
        bail!("'{} --version' failed: {}", tool.display(), String::from_utf8_lossy(&out.stderr).trim());
    }
    let raw = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let display_text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = display_text.lines().map(str::trim).filter(|l| !l.is_empty()).take(5).collect();
    if lines.is_empty() {
        bail!("'{} --version' printed nothing", tool.display());
    }
    Ok((raw, lines.join(" | ")))
}

/// Installed version of each R package; `None` when the package is not installed.
pub fn r_package_versions(rscript: &Path, packages: &[&str]) -> Result<BTreeMap<String, Option<String>>> {
    let names = packages.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(", ");
    let script = format!(r#"for (p in c({names})) cat(p, tryCatch(as.character(packageVersion(p)), error = function(e) "MISSING"), sep = "\t", fill = TRUE)"#);
    let out = Command::new(rscript).arg("-e").arg(script).output().with_context(|| format!("cannot run '{}'", rscript.display()))?;
    if !out.status.success() {
        bail!("'{} -e' failed: {}", rscript.display(), String::from_utf8_lossy(&out.stderr).trim());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let found: BTreeMap<String, Option<String>> =
        text.lines().filter_map(|l| l.split_once('\t')).map(|(p, v)| (p.trim().to_string(), (v.trim() != "MISSING").then(|| v.trim().to_string()))).collect();
    packages.iter().map(|p| found.get(*p).cloned().map(|v| (p.to_string(), v)).ok_or_else(|| anyhow!("R did not report a version for '{p}'"))).collect()
}

// ── Machine ─────────────────────────────────────────────────────────────────────────────────

pub struct Memory {
    pub effective: u64,
    pub host: u64,
    /// The cgroup memory file that limits this process below the host total, if any.
    pub limit_file: Option<PathBuf>,
}

/// Unlimited is `max` (v2) or a value near 2^63 (v1).
fn parse_limit(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok().filter(|n| *n < 1 << 60)
}

/// The tightest memory limit on the process's cgroup or any ancestor below `root`.
/// `proc_cgroup` is the content of `/proc/self/cgroup`; handles cgroup v2 and v1.
pub fn cgroup_memory_limit(root: &Path, proc_cgroup: &str) -> Option<(u64, PathBuf)> {
    let mut best: Option<(u64, PathBuf)> = None;
    for line in proc_cgroup.lines() {
        let mut fields = line.splitn(3, ':');
        let (_, controllers, path) = (fields.next()?, fields.next()?, fields.next()?);
        let (base, file) = match controllers {
            "" => (root.to_path_buf(), "memory.max"),
            c if c.split(',').any(|x| x == "memory") => (root.join("memory"), "memory.limit_in_bytes"),
            _ => continue,
        };
        let mut dir = base.join(path.trim_start_matches('/'));
        loop {
            let candidate = dir.join(file);
            if let Some(limit) = fs::read_to_string(&candidate).ok().as_deref().and_then(parse_limit)
                && best.as_ref().is_none_or(|(b, _)| limit < *b)
            {
                best = Some((limit, candidate));
            }
            if dir == base || !dir.pop() {
                break;
            }
        }
    }
    best
}

fn host_memory() -> Option<u64> {
    if let Ok(text) = fs::read_to_string("/proc/meminfo") {
        let kib = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?.split_whitespace().next()?.parse::<u64>().ok()?;
        return Some(kib * 1024);
    }
    let out = Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

pub fn memory() -> Option<Memory> {
    let host = host_memory()?;
    let limit = fs::read_to_string("/proc/self/cgroup").ok().and_then(|c| cgroup_memory_limit(Path::new("/sys/fs/cgroup"), &c));
    Some(match limit {
        Some((bytes, file)) if bytes < host => Memory { effective: bytes, host, limit_file: Some(file) },
        _ => Memory { effective: host, host, limit_file: None },
    })
}

/// Soft and hard limit on open files, as the shell reports them.
fn open_files() -> Option<(String, String)> {
    let out = Command::new("sh").args(["-c", "ulimit -Sn; ulimit -Hn"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    Some((lines.next()?.trim().to_string(), lines.next()?.trim().to_string()))
}

fn environment_from(env: impl Fn(&str) -> Option<String>, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(image) = env("APPTAINER_CONTAINER").or_else(|| env("SINGULARITY_CONTAINER")) {
        found.push(format!("apptainer: {image}"));
    } else if env("APPTAINER_NAME").is_some() || env("SINGULARITY_NAME").is_some() || exists("/.singularity.d") {
        found.push("apptainer".into());
    }
    if let Some(name) = env("PIXI_ENVIRONMENT_NAME") {
        found.push(format!("pixi: {name}"));
    } else if env("PIXI_PROJECT_ROOT").is_some() {
        found.push("pixi".into());
    }
    if exists("/.dockerenv") {
        found.push("docker".into());
    }
    found
}

/// Container or environment manager this process runs in; empty when neither.
pub fn environment() -> Vec<String> {
    environment_from(|k| std::env::var(k).ok(), |p| Path::new(p).exists())
}

// ── Report ──────────────────────────────────────────────────────────────────────────────────

pub struct ToolStatus {
    pub name: &'static str,
    pub path: Option<PathBuf>,
    pub version: Result<String, String>,
}

pub struct Report {
    pub tools: Vec<ToolStatus>,
    pub r_packages: Vec<(String, Result<String, String>)>,
    pub cores: usize,
    pub memory: Option<Memory>,
    pub open_files: Option<(String, String)>,
    pub environment: Vec<String>,
    pub warnings: Vec<String>,
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / GIB)
}

pub fn memory_warning(effective: u64) -> Option<String> {
    (effective < MIN_INDEX_MEMORY).then(|| {
        format!("memory {} is below {}: the full-human `sns index` build was given 32 GB in v0.6 and may fail here", gib(effective), gib(MIN_INDEX_MEMORY))
    })
}

/// `soft` is the shell's `ulimit -Sn`; `unlimited` and anything unparseable raise no warning.
pub fn open_files_warning(soft: &str) -> Option<String> {
    let n = soft.parse::<u64>().ok().filter(|n| *n < MIN_OPEN_FILES)?;
    Some(format!(
        "open-files soft limit {n} is below {MIN_OPEN_FILES}: the `sns index` build may fail with 'too many open files'; raise it with `ulimit -n {MIN_OPEN_FILES}`"
    ))
}

pub fn inspect(salmon: &Path, tools: &Tools) -> Report {
    let probes: [(&'static str, &Path); 5] =
        [("salmon", salmon), ("fastqc", &tools.fastqc), ("fasterp", &tools.fasterp), ("multiqc", &tools.multiqc), ("Rscript", &tools.rscript)];
    let statuses: Vec<ToolStatus> = probes
        .iter()
        .map(|(name, tool)| match resolve(tool) {
            None => ToolStatus { name, path: None, version: Err(format!("not found ({})", tool.display())) },
            Some(path) => {
                let version = tool_version(&path).map_err(|e| format!("{e:#}"));
                ToolStatus { name, path: Some(path), version }
            }
        })
        .collect();
    let rscript_ok = statuses.last().is_some_and(|s| s.version.is_ok());
    let package_versions = rscript_ok.then(|| r_package_versions(&tools.rscript, &R_PACKAGES));
    let r_packages = R_PACKAGES
        .iter()
        .map(|p| {
            let status = match &package_versions {
                None => Err("unknown: Rscript is unavailable".to_string()),
                Some(Ok(found)) => found.get(*p).cloned().flatten().ok_or_else(|| "not installed".to_string()),
                Some(Err(e)) => Err(format!("{e:#}")),
            };
            (p.to_string(), status)
        })
        .collect();
    let memory = memory();
    let open_files = open_files();
    let warnings =
        memory.iter().filter_map(|m| memory_warning(m.effective)).chain(open_files.iter().filter_map(|(soft, _)| open_files_warning(soft))).collect();
    Report {
        tools: statuses,
        r_packages,
        cores: std::thread::available_parallelism().map_or(1, usize::from),
        memory,
        open_files,
        environment: environment(),
        warnings,
    }
}

impl Report {
    /// Tools and R packages that are absent or failed to report a version.
    pub fn missing(&self) -> Vec<String> {
        let tools = self.tools.iter().filter(|t| t.version.is_err()).map(|t| t.name.to_string());
        let packages = self.r_packages.iter().filter(|(_, v)| v.is_err()).map(|(p, _)| format!("R package {p}"));
        tools.chain(packages).collect()
    }

    pub fn render(&self) -> String {
        let mut out = format!("sns {}\n\nTools\n", env!("CARGO_PKG_VERSION"));
        for t in &self.tools {
            let path = t.path.as_ref().map_or_else(|| "-".into(), |p| p.display().to_string());
            match &t.version {
                Ok(v) => writeln!(out, "  ok       {:<10} {v}  [{path}]", t.name),
                Err(e) => writeln!(out, "  MISSING  {:<10} {e}", t.name),
            }
            .unwrap();
        }
        for (package, version) in &self.r_packages {
            match version {
                Ok(v) => writeln!(out, "  ok       R {package:<8} {v}"),
                Err(e) => writeln!(out, "  MISSING  R {package:<8} {e}"),
            }
            .unwrap();
        }
        out += "\nMachine\n";
        writeln!(out, "  cores        {}", self.cores).unwrap();
        match &self.memory {
            Some(m) => match &m.limit_file {
                Some(file) => writeln!(out, "  memory       {} (cgroup limit {}; host {})", gib(m.effective), file.display(), gib(m.host)),
                None => writeln!(out, "  memory       {} (no cgroup limit)", gib(m.effective)),
            },
            None => writeln!(out, "  memory       unknown"),
        }
        .unwrap();
        match &self.open_files {
            Some((soft, hard)) => writeln!(out, "  open files   soft {soft}, hard {hard}"),
            None => writeln!(out, "  open files   unknown"),
        }
        .unwrap();
        let environment = if self.environment.is_empty() { "none detected".to_string() } else { self.environment.join(", ") };
        writeln!(out, "  environment  {environment}").unwrap();
        for warning in &self.warnings {
            writeln!(out, "\nWARNING: {warning}").unwrap();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn tool_version_rejects_nonzero_exit_with_output() {
        let root = tempfile::tempdir().unwrap();
        let tool = root.path().join("tool");
        fs::write(&tool, "#!/bin/sh\necho 'tool version 1.2'\nexit 1\n").unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(tool_version(&tool).is_err());
    }

    #[test]
    fn inspect_queries_r_packages_once() {
        let root = tempfile::tempdir().unwrap();
        let rscript = root.path().join("Rscript");
        let calls = root.path().join("calls");
        fs::write(
            &rscript,
            format!(
                "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'Rscript 4.3'; exit 0; fi\nif [ \"$1\" = \"-e\" ]; then echo call >> '{}'; printf 'tximport\\t1.2.3\\ndata.table\\t1.4.5\\n'; exit 0; fi\nexit 1\n",
                calls.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&rscript, fs::Permissions::from_mode(0o755)).unwrap();
        let tools = Tools { fastqc: "missing-fastqc".into(), fasterp: "missing-fasterp".into(), multiqc: "missing-multiqc".into(), rscript };

        let report = inspect(Path::new("missing-salmon"), &tools);

        assert_eq!(report.r_packages, [("tximport".into(), Ok("1.2.3".into())), ("data.table".into(), Ok("1.4.5".into()))]);
        assert_eq!(fs::read_to_string(calls).unwrap().lines().count(), 1);
    }

    #[test]
    fn cgroup_v2_takes_the_tightest_limit_on_the_path_to_the_root() {
        let root = tempfile::tempdir().unwrap();
        let leaf = root.path().join("user.slice/session.scope");
        fs::create_dir_all(&leaf).unwrap();
        fs::write(leaf.join("memory.max"), "max\n").unwrap();
        fs::write(root.path().join("user.slice/memory.max"), "17179869184\n").unwrap();
        fs::write(root.path().join("memory.max"), "8589934592\n").unwrap();
        let (limit, file) = cgroup_memory_limit(root.path(), "0::/user.slice/session.scope\n").unwrap();
        assert_eq!(limit, 8 << 30);
        assert_eq!(file, root.path().join("memory.max"));
        fs::remove_file(root.path().join("memory.max")).unwrap();
        assert_eq!(cgroup_memory_limit(root.path(), "0::/user.slice/session.scope\n").unwrap().0, 16 << 30);
    }

    #[test]
    fn cgroup_unlimited_and_v1() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("a")).unwrap();
        fs::write(root.path().join("a/memory.max"), "max\n").unwrap();
        assert!(cgroup_memory_limit(root.path(), "0::/a\n").is_none());
        fs::create_dir_all(root.path().join("memory/job")).unwrap();
        fs::write(root.path().join("memory/job/memory.limit_in_bytes"), "4294967296\n").unwrap();
        fs::write(root.path().join("memory/memory.limit_in_bytes"), "9223372036854771712\n").unwrap(); // v1 "unlimited"
        let (limit, _) = cgroup_memory_limit(root.path(), "12:cpu:/x\n4:memory:/job\n").unwrap();
        assert_eq!(limit, 4 << 30);
    }

    #[test]
    fn memory_warning_threshold() {
        assert!(memory_warning(31 << 30).unwrap().contains("below 32.0 GiB"));
        assert!(memory_warning(32 << 30).is_none());
    }

    #[test]
    fn open_files_warning_threshold() {
        assert!(open_files_warning("1024").unwrap().contains("below 2048"));
        assert!(open_files_warning("2047").is_some());
        assert!(open_files_warning("2048").is_none());
        assert!(open_files_warning("unlimited").is_none());
    }

    #[test]
    fn environment_detection() {
        let detect = |vars: &[(&str, &str)], paths: &[&str]| {
            let vars: HashMap<String, String> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            environment_from(|k| vars.get(k).cloned(), |p| paths.contains(&p))
        };
        assert!(detect(&[], &[]).is_empty());
        assert_eq!(detect(&[("APPTAINER_CONTAINER", "/x/sns.sif")], &[]), ["apptainer: /x/sns.sif"]);
        assert_eq!(detect(&[], &["/.singularity.d"]), ["apptainer"]);
        assert_eq!(detect(&[("PIXI_ENVIRONMENT_NAME", "default"), ("PIXI_PROJECT_ROOT", "/p")], &[]), ["pixi: default"]);
        assert_eq!(detect(&[("PIXI_PROJECT_ROOT", "/p")], &["/.dockerenv"]), ["pixi", "docker"]);
    }
}
