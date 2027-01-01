//! Pure-Rust E2E parity, determinism, wall-time, Peak RSS, and nightly telemetry gate for Ryo.
//!
//! Replaces the legacy Python orchestrator (`e2e-gate.py`) and oracle helpers (`oxlint_oracle.py`,
//! `ruff_oracle.py`, `torture.py`) directly inside the `e2e-shootout` binary via `e2e-shootout gate`.

use crate::torture;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MAX_GATE_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PROC_STATUS_BYTES: u64 = 64 * 1024;
const MAX_SCRATCH_BYTES: usize = 1024 * 1024;
const MAX_SCRATCH_LINES: usize = 65_536;

pub(crate) fn format_error(args: std::fmt::Arguments<'_>) -> String {
    let mut out = String::new();
    out.write_fmt(args).unwrap_or(());
    out
}

pub(crate) fn read_bounded_string(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path)
        .map_err(|err| format_error(format_args!("failed to read {}: {err}", path.display())))?;
    if meta.len() > MAX_GATE_FILE_BYTES {
        return Err(format_error(format_args!(
            "file {} exceeds {} byte cap ({} bytes)",
            path.display(),
            MAX_GATE_FILE_BYTES,
            meta.len()
        )));
    }
    fs::read_to_string(path)
        .map_err(|err| format_error(format_args!("failed to read {}: {err}", path.display())))
}

pub(crate) fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        write!(&mut out, "{byte:02x}").unwrap_or(());
    }
    out
}

const DEFAULT_INCREMENTAL_TARGETS: [&str; 5] = [
    "polars",
    "typescript",
    "dagster",
    "vscode",
    "tastemaker-on-ryo",
];

/// Pinned public real-world repositories used by `--nightly` when the private
/// `ryo-poc-evidence` archive is absent (e.g. clean GitHub-hosted runners).
const PUBLIC_NIGHTLY_REPOS: [(&str, &str, &str); 3] = [
    (
        "ruff",
        "https://github.com/astral-sh/ruff.git",
        "3ccbf96311adb14c043204f028d7ae2957a0f0a3",
    ),
    (
        "polars",
        "https://github.com/pola-rs/polars.git",
        "38fadba4f9197ffdb3d7c0db3acbd4ada1ef797d",
    ),
    (
        "typescript",
        "https://github.com/microsoft/TypeScript.git",
        "050880ce59e30b356b686bd3144efe24f875ebc8",
    ),
];

/// Deserialized summary emitted by one isolated `e2e-shootout` child invocation.
#[derive(Debug, Deserialize)]
pub struct ChildSummary {
    pub effective_workers: usize,
    pub rules_loaded: usize,
    pub files_listed: usize,
    pub files_selected: usize,
    pub selected_paths_sha256: String,
    pub live_paths_sha256: String,
    pub replayed_paths_sha256: String,
    pub wall_ms: f64,
    pub cpu_ms: f64,
    pub rows_emitted: usize,
    pub sha256_all: String,
    pub sha256_dedup: String,
    pub sha256_unsorted: String,
    pub unknowns: usize,
    pub unread: usize,
    #[serde(default)]
    pub refused_error: Option<String>,
    pub tally_reads: usize,
    pub tally_files: usize,
    pub tally_evaluated: usize,
    pub cache_replayed: usize,
    pub tally_refused_files: usize,
    pub tally_refused: usize,
    pub refused_files: Vec<String>,
    #[serde(default)]
    pub edited_file: Option<String>,
    #[serde(default)]
    pub warm_cache_loaded: Option<usize>,
    #[serde(default)]
    pub warm_cache_created: Option<usize>,
    pub proc_wall_s: f64,
    pub proc_cpu_s: f64,
    pub peak_rss_mb: f64,
}

/// Raw stdout/stderr/exit/wall-time capture from a spawned `e2e-shootout` child process.
pub struct ChildRun {
    pub rc: i32,
    pub proc_wall_s: f64,
    pub stdout: String,
    pub stderr: String,
}

/// Detailed oracle parity statistics for one target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OracleComparison {
    pub oracle_count: usize,
    pub actual_count: usize,
    pub exact_match: bool,
    pub missing: usize,
    pub extra: usize,
    pub missing_top: Vec<(String, usize)>,
    pub extra_top: Vec<(String, usize)>,
}

/// Metadata for a 1-file incremental edit pass.
#[derive(Clone, Debug, Serialize)]
pub struct IncrementalMeta {
    pub edited_file: Option<String>,
    pub tally_files: usize,
    pub files_listed: usize,
    pub tally_reads: usize,
    pub tally_evaluated: usize,
    pub cold_evaluated: usize,
    pub cache_replayed: usize,
    pub warm_cache_files: usize,
    pub warm_cache_loaded: usize,
    pub warm_cache_created: usize,
    pub warm_cache_reused: bool,
}

/// One measured row in the gate summary table, JSON report, and BMF output.
#[derive(Clone, Debug, Serialize)]
pub struct GateRow {
    pub target: String,
    pub pass: String,
    pub files: usize,
    pub rules: usize,
    pub parity: String,
    pub wall_s: f64,
    pub wall_budget_s: f64,
    pub cpu_s: f64,
    pub process_wall_s: f64,
    pub process_cpu_s: f64,
    pub rss_mb: f64,
    pub rss_budget_mb: f64,
    pub det: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_workers: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256_all: Option<String>,
    pub sha256_unsorted: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknowns: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<usize>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oracle: Option<OracleComparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inc_meta: Option<IncrementalMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused_files: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct BudgetsFile {
    defaults: DefaultsConfig,
    targets: BTreeMap<String, TargetConfig>,
}

#[derive(Debug, Deserialize)]
struct DefaultsConfig {
    workers: usize,
    fast_targets: Vec<String>,
    full_targets: Vec<String>,
    #[serde(default)]
    incremental_targets: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct TargetConfig {
    mode: String,
    #[serde(default)]
    repo_rel: Option<String>,
    #[serde(default)]
    cache_repo_rel: Option<String>,
    #[serde(skip)]
    repo_path_override: Option<PathBuf>,
    #[serde(default)]
    subdir: Option<String>,
    #[serde(default)]
    files_rel: Option<String>,
    #[serde(default)]
    request_rel: Option<String>,
    #[serde(default)]
    oracle_rel: Option<String>,
    unsorted_oracle_rel: Option<String>,
    #[serde(default, deserialize_with = "deserialize_publication_pin")]
    sha256_unsorted: Option<String>,
    #[serde(default)]
    tastemaker_pack_rel: Option<String>,
    #[serde(default)]
    subset: Option<String>,
    #[serde(default)]
    use_python_pack: bool,
    #[serde(default)]
    use_rust_pack: bool,
    #[serde(default)]
    use_typescript_pack: bool,
    #[serde(default)]
    native_oxlint_oracle: bool,
    #[serde(default)]
    oxlint_input_errors: Option<String>,
    #[serde(default)]
    expected_rules: Option<usize>,
    #[serde(default)]
    archived_findings: Option<usize>,
    #[serde(default)]
    expected_findings: Option<usize>,
    #[serde(default = "default_true")]
    require_exact_oracle: bool,
    #[serde(default)]
    max_oracle_missing: usize,
    #[serde(default)]
    max_oracle_extra: usize,
    #[serde(default)]
    dedup_compare: bool,
    #[serde(default)]
    max_unknowns: usize,
    #[serde(default)]
    max_refused_files: usize,
    max_cold_10w_wall_s: f64,
    max_cold_10w_rss_mb: f64,
    max_warm_10w_wall_s: f64,
    max_warm_10w_rss_mb: f64,
    max_cold_1w_wall_s: f64,
    max_cold_1w_rss_mb: f64,
    #[serde(default)]
    max_inc_1f_wall_s: Option<f64>,
    #[serde(default)]
    max_inc_1f_rss_mb: Option<f64>,
    #[serde(default)]
    max_inc_full_wall_s: Option<f64>,
    #[serde(default)]
    max_inc_full_rss_mb: Option<f64>,
}

fn deserialize_publication_pin<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let pin = String::deserialize(deserializer)?;
    if !valid_sha256(&pin) {
        return Err(serde::de::Error::custom(
            "sha256_unsorted must contain exactly 64 lowercase hex characters",
        ));
    }
    Ok(Some(pin))
}

fn valid_sha256(digest: &str) -> bool {
    if digest.len() != 64 {
        return false;
    }
    for &b in digest.as_bytes() {
        if !matches!(b, b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
    }
    true
}

fn has_byte(s: &str, needle: u8) -> bool {
    for &b in s.as_bytes() {
        if b == needle {
            return true;
        }
    }
    false
}

fn default_true() -> bool {
    true
}

#[derive(Debug)]
struct GateCli {
    fast: bool,
    full: bool,
    nightly: bool,
    torture: bool,
    incremental: bool,
    incremental_scope: String,
    bmf: bool,
    report_dir: Option<PathBuf>,
    targets: Vec<String>,
    workers: Option<usize>,
    budgets: Option<PathBuf>,
    binary: Option<PathBuf>,
    evidence_root: Option<PathBuf>,
    targets_cache: Option<PathBuf>,
}

fn parse_gate_cli(args: Vec<String>) -> Result<GateCli, String> {
    let mut cli = GateCli {
        fast: false,
        full: false,
        nightly: false,
        torture: false,
        incremental: false,
        incremental_scope: String::from("file"),
        bmf: false,
        report_dir: None,
        targets: Vec::with_capacity(4),
        workers: None,
        budgets: None,
        binary: None,
        evidence_root: None,
        targets_cache: None,
    };
    let mut err_buf = String::with_capacity(128);
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--fast" => cli.fast = true,
            "--full" => cli.full = true,
            "--nightly" => cli.nightly = true,
            "--torture" => cli.torture = true,
            "--incremental" => cli.incremental = true,
            "--bmf" => cli.bmf = true,
            "--incremental-scope" => {
                let Some(val) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                if val != "file" && val != "full" {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "invalid --incremental-scope {val:?}; expected 'file' or 'full'"
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
                cli.incremental_scope = val;
            }
            "--report-dir" => {
                let Some(val) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                cli.report_dir = Some(PathBuf::from(val));
            }
            "--target" => {
                let Some(val) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                cli.targets.push(val);
            }
            "--workers" => {
                let Some(raw) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                let parsed = match raw.parse::<usize>() {
                    Ok(n) => n,
                    Err(err) => {
                        err_buf.clear();
                        write!(&mut err_buf, "invalid --workers {raw:?}: {err}").unwrap_or(());
                        return Err(err_buf);
                    }
                };
                if parsed == 0 {
                    err_buf.clear();
                    err_buf.push_str("--workers must be >= 1");
                    return Err(err_buf);
                }
                cli.workers = Some(parsed);
            }
            "--budgets" => {
                let Some(val) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                cli.budgets = Some(PathBuf::from(val));
            }
            "--binary" => {
                let Some(val) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                cli.binary = Some(PathBuf::from(val));
            }
            "--evidence-root" => {
                let Some(val) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                cli.evidence_root = Some(PathBuf::from(val));
            }
            "--targets-cache" => {
                let Some(val) = iter.next() else {
                    err_buf.clear();
                    write!(&mut err_buf, "{arg} requires a value").unwrap_or(());
                    return Err(err_buf);
                };
                cli.targets_cache = Some(PathBuf::from(val));
            }
            "--help" | "-h" => {
                err_buf.clear();
                err_buf.push_str(
                    "usage: e2e-shootout gate [--fast|--full|--nightly|--torture|--incremental] \
                     [--incremental-scope file|full] [--bmf] [--report-dir <dir>] [--target <name>]... \
                     [--workers <n>] [--budgets <path>] [--binary <path>] [--evidence-root <path>] \
                     [--targets-cache <path>]",
                );
                return Err(err_buf);
            }
            other => {
                err_buf.clear();
                write!(&mut err_buf, "unknown gate argument: {other}").unwrap_or(());
                return Err(err_buf);
            }
        }
    }
    Ok(cli)
}

/// Read kernel Peak RSS (VmHWM) in MB (1 MB = 1024 KiB) from `/proc/self/status` on Linux.
pub fn current_peak_rss_mb() -> f64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(file) = fs::File::open("/proc/self/status") {
            let mut status = String::with_capacity(4096);
            if file
                .take(MAX_PROC_STATUS_BYTES)
                .read_to_string(&mut status)
                .is_ok()
            {
                return parse_vm_hwm_mb(&status).unwrap_or(0.0);
            }
        }
    }
    0.0
}

/// Extract `VmHWM:` in MiB (1 MB = 1024 KiB) from Linux `/proc/self/status` content.
pub fn parse_vm_hwm_mb(status: &str) -> Option<f64> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kib = rest.split_whitespace().next()?.parse::<f64>().ok()?;
            return Some(kib / 1024.0);
        }
    }
    None
}

/// Run an isolated `e2e-shootout` child process and capture its stdout, stderr, exit code, and wall time.
pub fn run_child(binary: &Path, args: &[String]) -> Result<ChildRun, String> {
    let t0 = Instant::now();
    let output = Command::new(binary)
        .args(args)
        .output()
        .map_err(|err| format_error(format_args!("failed to spawn {}: {err}", binary.display())))?;
    let proc_wall_s = t0.elapsed().as_secs_f64();
    Ok(ChildRun {
        rc: output.status.code().unwrap_or(1),
        proc_wall_s,
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Parse the JSON summary line emitted by an `e2e-shootout` child run.
pub fn parse_summary(stdout: &str, label: &str) -> Result<ChildSummary, String> {
    let mut json_line: Option<&str> = None;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('{') {
            json_line = Some(trimmed);
            break;
        }
    }
    let Some(trimmed) = json_line else {
        return Err(format_error(format_args!(
            "{label}: no JSON summary emitted on stdout"
        )));
    };
    let summary = serde_json::from_str::<ChildSummary>(trimmed)
        .map_err(|err| format_error(format_args!("{label}: malformed JSON summary: {err}")))?;
    if summary.effective_workers == 0 {
        return Err(format_error(format_args!(
            "{label}: effective_workers must be >= 1"
        )));
    }
    if summary.rules_loaded == 0 {
        return Err(format_error(format_args!(
            "{label}: rules_loaded must be >= 1"
        )));
    }
    let mut err_buf = String::with_capacity(128);
    for (metric, value) in [
        ("wall_ms", summary.wall_ms),
        ("cpu_ms", summary.cpu_ms),
        ("proc_wall_s", summary.proc_wall_s),
        ("proc_cpu_s", summary.proc_cpu_s),
    ] {
        if !value.is_finite() || value < 0.0 {
            err_buf.clear();
            write!(&mut err_buf, "{label}: invalid {metric} value {value}").unwrap_or(());
            return Err(err_buf);
        }
    }
    if !summary.peak_rss_mb.is_finite() || summary.peak_rss_mb <= 0.0 {
        return Err(format_error(format_args!(
            "{label}: invalid peak_rss_mb value {} (must be > 0.0)",
            summary.peak_rss_mb
        )));
    }
    if summary.files_selected > summary.files_listed {
        return Err(format_error(format_args!(
            "{label}: files_selected ({}) > files_listed ({})",
            summary.files_selected, summary.files_listed
        )));
    }
    if summary.files_listed > 0 && summary.files_selected == 0 {
        return Err(format_error(format_args!(
            "{label}: files_selected must be >= 1 when files_listed ({}) > 0",
            summary.files_listed
        )));
    }
    if summary.tally_refused_files > summary.files_selected {
        return Err(format_error(format_args!(
            "{label}: tally_refused_files ({}) > files_selected ({})",
            summary.tally_refused_files, summary.files_selected
        )));
    }
    if summary.tally_refused < summary.tally_refused_files {
        return Err(format_error(format_args!(
            "{label}: tally_refused ({}) < tally_refused_files ({})",
            summary.tally_refused, summary.tally_refused_files
        )));
    }
    if summary.refused_files.len() != summary.tally_refused_files {
        return Err(format_error(format_args!(
            "{label}: refused_files len ({}) != tally_refused_files ({})",
            summary.refused_files.len(),
            summary.tally_refused_files
        )));
    }
    if summary.tally_files.saturating_add(summary.cache_replayed) != summary.files_selected {
        return Err(format_error(format_args!(
            "{label}: incomplete file accounting: tally_files({}) + cache_replayed({}) != files_selected({})",
            summary.tally_files, summary.cache_replayed, summary.files_selected
        )));
    }
    for (field, digest) in [
        ("sha256_all", &summary.sha256_all),
        ("sha256_dedup", &summary.sha256_dedup),
        ("sha256_unsorted", &summary.sha256_unsorted),
        ("selected_paths_sha256", &summary.selected_paths_sha256),
        ("live_paths_sha256", &summary.live_paths_sha256),
        ("replayed_paths_sha256", &summary.replayed_paths_sha256),
    ] {
        if !valid_sha256(digest) {
            err_buf.clear();
            write!(&mut err_buf, "{label}: invalid {field} digest {digest:?}").unwrap_or(());
            return Err(err_buf);
        }
    }
    Ok(summary)
}

pub(crate) fn locate_repo_root() -> Result<PathBuf, String> {
    // Prefer Cargo compile-time manifest dir when running inside the repository tree.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(root) = manifest_dir.ancestors().nth(4)
        && root.join("tools/perf/e2e-gate/budgets.toml").is_file()
    {
        return Ok(root.to_path_buf());
    }
    let cwd = env::current_dir()
        .map_err(|err| format_error(format_args!("failed to read cwd: {err}")))?;
    for ancestor in cwd.ancestors() {
        if Path::join(ancestor, "tools/perf/e2e-gate/budgets.toml").is_file() {
            return Ok(ancestor.to_path_buf());
        }
    }
    Err(String::from(
        "could not locate repository root containing tools/perf/e2e-gate/budgets.toml",
    ))
}

fn discover_evidence_root(cli_value: Option<&Path>, repo_root: &Path) -> Option<PathBuf> {
    if let Some(explicit) = cli_value {
        return explicit.is_dir().then(|| {
            explicit
                .canonicalize()
                .unwrap_or_else(|_| explicit.to_path_buf())
        });
    }
    if let Ok(env_val) = env::var("RYO_EVIDENCE_ROOT")
        && !env_val.is_empty()
    {
        let candidate = PathBuf::from(env_val);
        if candidate.is_dir() {
            return Some(candidate.canonicalize().unwrap_or(candidate));
        }
    }
    for depth in [1_usize, 2_usize] {
        if let Some(base) = repo_root.ancestors().nth(depth) {
            let candidate = Path::join(base, "ryo-poc-evidence/next/build");
            if candidate.is_dir() {
                return Some(candidate.canonicalize().unwrap_or(candidate));
            }
        }
    }
    None
}

fn discover_targets_cache(cli_value: Option<&Path>) -> PathBuf {
    if let Some(explicit) = cli_value {
        return explicit.to_path_buf();
    }
    if let Ok(env_val) = env::var("RYO_TARGETS_CACHE")
        && !env_val.is_empty()
    {
        return PathBuf::from(env_val);
    }
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    home.join(".cache/idiomatic/targets")
}

pub(crate) fn ensure_public_repo(
    name: &str,
    url: &str,
    rev: &str,
    targets_cache: &Path,
) -> Result<PathBuf, String> {
    let dest = targets_cache.join("nightly").join(name);
    if dest.is_dir() {
        let dest_str = dest.display().to_string();
        let head = Command::new("git")
            .args(["-C", &dest_str, "rev-parse", "HEAD"])
            .output();
        let status = Command::new("git")
            .args(["-C", &dest_str, "status", "--porcelain"])
            .output();
        if let (Ok(head_out), Ok(status_out)) = (head, status)
            && head_out.status.success()
            && status_out.status.success()
            && String::from_utf8_lossy(&head_out.stdout).trim() == rev
            && status_out.stdout.is_empty()
        {
            return Ok(dest.canonicalize().unwrap_or(dest));
        }
        drop(fs::remove_dir_all(&dest));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format_error(format_args!("failed to create {}: {err}", parent.display()))
        })?;
    }
    let run_git = |args: &[&str]| -> Result<(), String> {
        let out = Command::new("git")
            .args(args)
            .output()
            .map_err(|err| format_error(format_args!("git {} failed: {err}", args.join(" "))))?;
        if !out.status.success() {
            return Err(format_error(format_args!(
                "git {} exited {}: {}",
                args.join(" "),
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(())
    };
    let dest_str = dest.display().to_string();
    run_git(&["init", "-q", &dest_str])?;
    run_git(&["-C", &dest_str, "fetch", "--depth", "1", url, rev])?;
    run_git(&["-C", &dest_str, "checkout", "-q", "--detach", "FETCH_HEAD"])?;
    Ok(dest)
}

pub(crate) fn resolve_repo_path(
    cfg: &TargetConfig,
    evidence_root: Option<&Path>,
    targets_cache: &Path,
) -> Result<PathBuf, String> {
    let raw = if let Some(ref explicit) = cfg.repo_path_override {
        explicit.clone()
    } else if let Some(ref rel) = cfg.repo_rel {
        let root = evidence_root.ok_or_else(|| {
            format_error(format_args!("evidence root required for repo_rel={rel}"))
        })?;
        root.join(rel)
    } else if let Some(ref rel) = cfg.cache_repo_rel {
        targets_cache.join(rel)
    } else {
        return Err(String::from(
            "target configuration missing repo_rel and cache_repo_rel",
        ));
    };
    Ok(raw.canonicalize().unwrap_or(raw))
}

pub(crate) fn build_base_args(
    cfg: &TargetConfig,
    evidence_root: Option<&Path>,
    targets_cache: &Path,
    py_pack: &Path,
    rs_pack: &Path,
    ts_pack: &Path,
    work_dir: &Path,
) -> Result<(Vec<String>, Option<PathBuf>), String> {
    let repo_path = resolve_repo_path(cfg, evidence_root, targets_cache)?;
    if !repo_path.is_dir() {
        return Err(format_error(format_args!(
            "target repo missing: {}",
            repo_path.display()
        )));
    }
    let mut args = vec![
        String::from("--mode"),
        cfg.mode.clone(),
        String::from("--repo-root"),
        repo_path.display().to_string(),
    ];
    if let Some(ref subdir) = cfg.subdir {
        args.push(String::from("--subdir"));
        args.push(subdir.clone());
    }
    if let Some(ref files_rel) = cfg.files_rel {
        let root = evidence_root
            .ok_or_else(|| format_error(format_args!("evidence root missing for {files_rel}")))?;
        let files_path = root.join(files_rel);
        if !files_path.is_file() {
            return Err(format_error(format_args!(
                "files list missing: {}",
                files_path.display()
            )));
        }
        args.push(String::from("--files-list"));
        args.push(files_path.display().to_string());
    }
    if let Some(ref request_rel) = cfg.request_rel {
        let root = evidence_root
            .ok_or_else(|| format_error(format_args!("evidence root missing for {request_rel}")))?;
        let mut req_path = root.join(request_rel);
        if !req_path.is_file() {
            return Err(format_error(format_args!(
                "request json missing: {}",
                req_path.display()
            )));
        }
        if cfg.mode == "python" {
            // The archived corpus request selects the historical default profile.
            // Keep the corpus parser, files and project settings. Use the current
            // pack for queries, modules, applicability and observation producers.
            let raw = read_bounded_string(&req_path)?;
            let mut request: serde_json::Value = serde_json::from_str(&raw).map_err(|err| {
                format_error(format_args!(
                    "invalid JSON in {}: {err}",
                    req_path.display()
                ))
            })?;
            let obj = request.as_object_mut().ok_or_else(|| {
                format_error(format_args!("{} must be a JSON object", req_path.display()))
            })?;
            drop(obj.remove("selected_rules"));
            drop(obj.remove("query_modules"));
            drop(obj.remove("rule_observations"));
            let manifest_raw =
                read_bounded_string(&py_pack.join("benchmark.toml")).map_err(|err| {
                    format_error(format_args!(
                        "failed to read Python pack benchmark.toml: {err}"
                    ))
                })?;
            let manifest: toml::Table = toml::from_str(&manifest_raw).map_err(|err| {
                format_error(format_args!("invalid Python pack benchmark.toml: {err}"))
            })?;
            let applicability = manifest
                .get("rule-applicability")
                .ok_or_else(|| String::from("benchmark.toml missing rule-applicability"))?;
            let applicability_json = serde_json::to_value(applicability).map_err(|err| {
                format_error(format_args!("failed to convert rule-applicability: {err}"))
            })?;
            obj.insert(String::from("rule_applicability"), applicability_json);
            let file_name = req_path.file_name().ok_or_else(|| {
                format_error(format_args!(
                    "request path has no filename: {}",
                    req_path.display()
                ))
            })?;
            let rewritten = work_dir.join(file_name);
            let encoded = serde_json::to_string(&request).map_err(|err| {
                format_error(format_args!("failed to encode sanitized request: {err}"))
            })?;
            fs::write(&rewritten, encoded).map_err(|err| {
                format_error(format_args!(
                    "failed to write {}: {err}",
                    rewritten.display()
                ))
            })?;
            req_path = rewritten;
        }
        args.push(String::from("--request-json"));
        args.push(req_path.display().to_string());
    }
    if cfg.use_python_pack {
        args.push(String::from("--python-pack"));
        args.push(py_pack.display().to_string());
        args.push(String::from("--include-ruf100"));
    }
    if cfg.use_rust_pack {
        args.push(String::from("--rust-pack"));
        args.push(rs_pack.display().to_string());
    }
    if cfg.use_typescript_pack {
        args.push(String::from("--typescript-pack"));
        args.push(ts_pack.display().to_string());
    }
    if let Some(ref tm_rel) = cfg.tastemaker_pack_rel {
        let root = evidence_root
            .ok_or_else(|| format_error(format_args!("evidence root missing for {tm_rel}")))?;
        let tm_pack = root.join(tm_rel);
        if !tm_pack.is_file() && !tm_pack.is_dir() {
            return Err(format_error(format_args!(
                "tastemaker pack missing: {}",
                tm_pack.display()
            )));
        }
        args.push(String::from("--tastemaker-pack"));
        args.push(tm_pack.display().to_string());
    }
    if let Some(ref subset) = cfg.subset {
        args.push(String::from("--subset"));
        args.push(subset.clone());
    }
    let oracle_path = if let Some(ref oracle_rel) = cfg.oracle_rel {
        let root = evidence_root
            .ok_or_else(|| format_error(format_args!("evidence root missing for {oracle_rel}")))?;
        let path = root.join(oracle_rel);
        if !path.is_file() {
            return Err(format_error(format_args!(
                "oracle missing: {}",
                path.display()
            )));
        }
        Some(path)
    } else {
        None
    };
    Ok((args, oracle_path))
}

pub(crate) fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|err| format_error(format_args!("failed to read {}: {err}", path.display())))?;
    let mut hasher = Sha256::new();
    let read_res: std::io::Result<()> = (|| {
        let mut buf = [0_u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(())
    })();
    read_res
        .map_err(|err| format_error(format_args!("failed to read {}: {err}", path.display())))?;
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        write!(&mut out, "{byte:02x}").unwrap_or(());
    }
    Ok(out)
}

pub(crate) fn which_binary(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for mut candidate in env::split_paths(&path_var) {
        candidate.push(name);
        if candidate.is_file() {
            return Some(candidate.canonicalize().unwrap_or(candidate));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Pure-Rust native oxlint oracle (replaces tools/perf/e2e-gate/oxlint_oracle.py)
// ---------------------------------------------------------------------------

#[cfg(test)]
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OracleFinding {
    rule: String,
    file: String,
    start: usize,
    end: usize,
}

#[derive(Serialize)]
struct OracleFindingRef<'a> {
    rule: &'a str,
    file: &'a str,
    start: usize,
    end: usize,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WorkloadInventoryItem {
    files: Vec<String>,
    rules: Vec<String>,
}

enum OxlintParseError {
    Unclassified,
    MissingFilename,
    MissingSpan,
    InvalidSpan,
}

fn extract_oxlint_finding(
    diagnostic: &serde_json::Value,
) -> Result<(&str, &str, &str, usize, usize), OxlintParseError> {
    let Some(code) = diagnostic.get("code").and_then(serde_json::Value::as_str) else {
        return Err(OxlintParseError::Unclassified);
    };
    let Some((prefix, inner)) = code
        .split_once('(')
        .and_then(|(left, right)| right.strip_suffix(')').map(|name| (left, name)))
        .filter(|(left, name)| {
            !left.is_empty()
                && !name.is_empty()
                && !has_byte(left, b')')
                && !has_byte(name, b'(')
                && !has_byte(name, b')')
        })
    else {
        return Err(OxlintParseError::Unclassified);
    };
    let Some(file) = diagnostic
        .get("filename")
        .and_then(serde_json::Value::as_str)
    else {
        return Err(OxlintParseError::MissingFilename);
    };
    let Some(span) = diagnostic
        .get("labels")
        .and_then(serde_json::Value::as_array)
        .and_then(|labels| labels.first())
        .and_then(|label| label.get("span"))
    else {
        return Err(OxlintParseError::MissingSpan);
    };
    let Some(start_i64) = span.get("offset").and_then(serde_json::Value::as_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    let Some(len_i64) = span.get("length").and_then(serde_json::Value::as_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    if start_i64 < 0 || len_i64 < 0 {
        return Err(OxlintParseError::InvalidSpan);
    }
    let Ok(start) = usize::try_from(start_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    let Ok(length) = usize::try_from(len_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    Ok((prefix, inner, file, start, start + length))
}

#[cfg(test)]
pub(crate) fn parse_oxlint_finding(
    diagnostic: &serde_json::Value,
    files: &BTreeSet<String>,
    rules: &BTreeSet<String>,
) -> Result<OracleFinding, String> {
    let (prefix, inner, file, start, end) =
        extract_oxlint_finding(diagnostic).map_err(|kind| match kind {
            OxlintParseError::Unclassified => format_error(format_args!(
                "oxlint returned an unclassified diagnostic: {diagnostic}"
            )),
            OxlintParseError::MissingFilename => format_error(format_args!(
                "oxlint diagnostic missing filename: {diagnostic}"
            )),
            OxlintParseError::MissingSpan => format_error(format_args!(
                "oxlint diagnostic missing primary label span: {diagnostic}"
            )),
            OxlintParseError::InvalidSpan => {
                let span = diagnostic
                    .get("labels")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|labels| labels.first())
                    .and_then(|label| label.get("span"));
                match span {
                    Some(s) => format_error(format_args!("invalid oxlint span: {s}")),
                    None => format_error(format_args!("invalid oxlint span: {diagnostic}")),
                }
            }
        })?;
    let mut rule = String::with_capacity(prefix.len() + 1 + inner.len());
    rule.push_str(prefix);
    rule.push('.');
    rule.push_str(inner);
    if !rules.contains(&rule) || !files.contains(file) {
        return Err(format_error(format_args!(
            "oxlint reported a finding outside the workload: {file} {rule}"
        )));
    }
    Ok(OracleFinding {
        rule,
        file: file.to_owned(),
        start,
        end,
    })
}

pub(crate) fn generate_oxlint_oracle(
    pack: &Path,
    root: &Path,
    output: &Path,
    inventory: &[WorkloadInventoryItem],
    error_fixture: Option<&Path>,
) -> Result<(), String> {
    let manifest_raw = read_bounded_string(&pack.join("benchmark.toml")).map_err(|err| {
        format_error(format_args!(
            "failed to read {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let manifest: toml::Table = toml::from_str(&manifest_raw).map_err(|err| {
        format_error(format_args!(
            "invalid {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let expected_shas: Vec<&str> = manifest
        .get("sha256")
        .and_then(toml::Value::as_array)
        .map(|arr| arr.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    let version = manifest
        .get("version")
        .and_then(toml::Value::as_str)
        .unwrap_or("unknown");
    let binary = which_binary("oxlint").ok_or_else(|| {
        format_error(format_args!(
            "install oxlint {version} pinned by {}/benchmark.toml",
            pack.display()
        ))
    })?;
    let actual_sha = sha256_file_hex(&binary)?;
    if !expected_shas.iter().any(|sha| *sha == actual_sha) {
        return Err(format_error(format_args!(
            "install oxlint {version} pinned by {}/benchmark.toml",
            pack.display()
        )));
    }
    let [workload] = inventory else {
        return Err(format_error(format_args!(
            "expected 1 workload inventory entry, got {}",
            inventory.len()
        )));
    };
    let files: BTreeSet<String> = workload.files.iter().cloned().collect();
    let rules: BTreeSet<String> = workload.rules.iter().cloned().collect();
    let manifest_defaults: BTreeSet<String> = manifest
        .get("defaults")
        .and_then(toml::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if rules != manifest_defaults {
        return Err(String::from(
            "resolved workload differs from the pinned oxlint rule inventory",
        ));
    }
    if files.is_empty()
        || rules.is_empty()
        || files.len() != workload.files.len()
        || rules.len() != workload.rules.len()
    {
        return Err(String::from(
            "expected a nonempty inventory with unique files and rules",
        ));
    }

    let config_path = output.with_extension("oxlintrc.json");
    let mut oxlint_rules = serde_json::Map::new();
    for rule in &rules {
        let stripped = rule.strip_prefix("eslint.").unwrap_or(rule);
        let key = stripped.replacen('.', "/", 1);
        oxlint_rules.insert(key, serde_json::Value::from("warn"));
    }
    let config_json = serde_json::json!({
        "categories": { "correctness": "off" },
        "rules": oxlint_rules,
    });
    fs::write(
        &config_path,
        serde_json::to_string(&config_json).map_err(|err| err.to_string())?,
    )
    .map_err(|err| {
        format_error(format_args!(
            "failed to write {}: {err}",
            config_path.display()
        ))
    })?;
    let resolved_config = config_path.canonicalize().unwrap_or(config_path);
    let base_args = [
        String::from("-c"),
        resolved_config.display().to_string(),
        String::from("--disable-nested-config"),
        String::from("--no-ignore"),
    ];

    let print_cfg = Command::new(&binary)
        .args(&base_args)
        .arg("--print-config")
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("oxlint --print-config failed: {err}")))?;
    if !print_cfg.status.success() {
        return Err(format_error(format_args!(
            "oxlint --print-config exited {}: {}",
            print_cfg.status,
            String::from_utf8_lossy(&print_cfg.stderr)
        )));
    }
    let settings: serde_json::Value = serde_json::from_slice(&print_cfg.stdout)
        .map_err(|err| format_error(format_args!("invalid oxlint --print-config JSON: {err}")))?;
    let mut enabled = BTreeSet::new();
    let mut norm_buf = String::with_capacity(64);
    if let Some(map) = settings.get("rules").and_then(serde_json::Value::as_object) {
        for (key, severity) in map {
            if severity.as_str() != Some("off") {
                norm_buf.clear();
                if let Some((prefix, rest)) = key.split_once('/') {
                    norm_buf.push_str(prefix);
                    norm_buf.push('.');
                    norm_buf.push_str(rest);
                } else {
                    norm_buf.push_str("eslint.");
                    norm_buf.push_str(key);
                }
                enabled.insert(std::mem::take(&mut norm_buf));
            }
        }
    }
    if enabled != rules {
        let diff: Vec<&String> = enabled.symmetric_difference(&rules).collect();
        return Err(format_error(format_args!(
            "oxlint enabled a different rule set: {diff:?}"
        )));
    }

    let sorted_files: Vec<&String> = files.iter().collect();
    let debug_files = Command::new(&binary)
        .args(&base_args)
        .arg("--debug=files")
        .arg("--")
        .args(&sorted_files)
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("oxlint --debug=files failed: {err}")))?;
    if !debug_files.status.success() {
        return Err(format_error(format_args!(
            "oxlint --debug=files exited {}: {}",
            debug_files.status,
            String::from_utf8_lossy(&debug_files.stderr)
        )));
    }
    let mut listed: Vec<String> = String::from_utf8_lossy(&debug_files.stdout)
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    listed.sort_unstable();
    let expected_sorted: Vec<String> = files.iter().cloned().collect();
    if listed != expected_sorted {
        return Err(String::from("oxlint selected different files"));
    }

    let proc_out = Command::new(&binary)
        .args(&base_args)
        .arg("--format=json")
        .arg("--")
        .args(&sorted_files)
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("oxlint --format=json failed: {err}")))?;
    let rc = proc_out.status.code().unwrap_or(2);
    if rc != 0 && rc != 1 {
        return Err(format_error(format_args!(
            "oxlint failed ({rc}): {}",
            String::from_utf8_lossy(&proc_out.stderr)
        )));
    }
    let result: serde_json::Value = serde_json::from_slice(&proc_out.stdout)
        .map_err(|err| format_error(format_args!("invalid oxlint JSON output: {err}")))?;
    let num_files = result
        .get("number_of_files")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let num_rules = result
        .get("number_of_rules")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    if (num_files, num_rules) != (files.len(), rules.len()) {
        return Err(String::from(
            "oxlint execution counts differ from the resolved workload",
        ));
    }

    let mut input_errors: Vec<String> = Vec::with_capacity(16);
    let out_raw = fs::File::create(output).map_err(|err| {
        format_error(format_args!("failed to create {}: {err}", output.display()))
    })?;
    let mut out_file = BufWriter::new(out_raw);
    let mut rule_buf = String::with_capacity(64);
    let mut err_buf = String::with_capacity(128);
    let mut json_buf: Vec<u8> = Vec::with_capacity(256);
    if let Some(diags) = result
        .get("diagnostics")
        .and_then(serde_json::Value::as_array)
    {
        for diag in diags {
            let has_code = diag
                .get("code")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|c| !c.is_empty());
            if !has_code
                && diag.get("severity").and_then(serde_json::Value::as_str) == Some("error")
            {
                let fname = diag
                    .get("filename")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if !BTreeSet::contains(&files, fname) {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "unexpected input error outside workload: {diag}"
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
                let spans: Vec<[i64; 2]> = diag
                    .get("labels")
                    .and_then(serde_json::Value::as_array)
                    .map(|labels| {
                        labels
                            .iter()
                            .filter_map(|label| label.get("span"))
                            .filter_map(|span| {
                                Some([span.get("offset")?.as_i64()?, span.get("length")?.as_i64()?])
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let err_val = serde_json::json!({
                    "file": fname,
                    "message": diag.get("message").and_then(serde_json::Value::as_str).unwrap_or(""),
                    "spans": spans,
                });
                json_buf.clear();
                if let Err(err) = serde_json::to_writer(&mut json_buf, &err_val) {
                    err_buf.clear();
                    write!(&mut err_buf, "{err}").unwrap_or(());
                    return Err(err_buf);
                }
                match String::from_utf8(std::mem::take(&mut json_buf)) {
                    Ok(line) => input_errors.push(line),
                    Err(err) => {
                        err_buf.clear();
                        write!(&mut err_buf, "{err}").unwrap_or(());
                        return Err(err_buf);
                    }
                }
            } else {
                let (prefix, inner, file, start, end) = match extract_oxlint_finding(diag) {
                    Ok(parsed) => parsed,
                    Err(OxlintParseError::Unclassified) => {
                        err_buf.clear();
                        write!(
                            &mut err_buf,
                            "oxlint returned an unclassified diagnostic: {diag}"
                        )
                        .unwrap_or(());
                        return Err(err_buf);
                    }
                    Err(OxlintParseError::MissingFilename) => {
                        err_buf.clear();
                        write!(&mut err_buf, "oxlint diagnostic missing filename: {diag}")
                            .unwrap_or(());
                        return Err(err_buf);
                    }
                    Err(OxlintParseError::MissingSpan) => {
                        err_buf.clear();
                        write!(
                            &mut err_buf,
                            "oxlint diagnostic missing primary label span: {diag}"
                        )
                        .unwrap_or(());
                        return Err(err_buf);
                    }
                    Err(OxlintParseError::InvalidSpan) => {
                        err_buf.clear();
                        write!(&mut err_buf, "invalid oxlint span: {diag}").unwrap_or(());
                        return Err(err_buf);
                    }
                };
                rule_buf.clear();
                rule_buf.push_str(prefix);
                rule_buf.push('.');
                rule_buf.push_str(inner);
                if !BTreeSet::contains(&rules, &rule_buf) || !BTreeSet::contains(&files, file) {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "oxlint reported a finding outside the workload: {file} {rule_buf}"
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
                let row = OracleFindingRef {
                    rule: &rule_buf,
                    file,
                    start,
                    end,
                };
                if let Err(err) = serde_json::to_writer(&mut out_file, &row) {
                    err_buf.clear();
                    write!(&mut err_buf, "{err}").unwrap_or(());
                    return Err(err_buf);
                }
                if let Err(err) = writeln!(out_file) {
                    err_buf.clear();
                    write!(&mut err_buf, "failed writing oracle: {err}").unwrap_or(());
                    return Err(err_buf);
                }
            }
        }
    }
    out_file
        .flush()
        .map_err(|err| format_error(format_args!("failed flushing oracle: {err}")))?;
    input_errors.sort_unstable();
    let mut expected_errors: Vec<String> = match error_fixture {
        Some(path) => read_bounded_string(path)?
            .lines()
            .map(ToOwned::to_owned)
            .collect(),
        None => Vec::new(),
    };
    expected_errors.sort_unstable();
    if input_errors != expected_errors {
        return Err(format_error(format_args!(
            "oxlint input errors differ from the corpus fixture: {input_errors:?}"
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Pure-Rust native Ruff delta oracle (replaces tools/perf/e2e-gate/ruff_oracle.py)
// ---------------------------------------------------------------------------

#[cfg(test)]
fn compute_line_starts(data: &[u8]) -> Vec<usize> {
    let mut starts = vec![if data.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    }];
    let mut idx = 0_usize;
    while idx < data.len() {
        if data[idx] == b'\r' {
            if idx + 1 < data.len() && data[idx + 1] == b'\n' {
                idx += 2;
            } else {
                idx += 1;
            }
            starts.push(idx);
        } else if data[idx] == b'\n' {
            idx += 1;
            starts.push(idx);
        } else {
            idx += 1;
        }
    }
    starts
}

enum RuffOffsetError {
    ZeroRow,
    RowOutOfRange(usize),
    InvalidUtf8(std::str::Utf8Error),
}

fn ruff_byte_offset_raw(
    data: &[u8],
    starts: &[usize],
    row: usize,
    column: usize,
) -> Result<usize, RuffOffsetError> {
    let Some(row_idx) = row.checked_sub(1) else {
        return Err(RuffOffsetError::ZeroRow);
    };
    let Some(&start) = starts.get(row_idx) else {
        return Err(RuffOffsetError::RowOutOfRange(row));
    };
    let end = if row_idx + 1 < starts.len() {
        starts[row_idx + 1]
    } else {
        data.len()
    };
    let line = std::str::from_utf8(&data[start..end]).map_err(RuffOffsetError::InvalidUtf8)?;
    let char_count = column.saturating_sub(1);
    let byte_delta = line
        .char_indices()
        .nth(char_count)
        .map_or(line.len(), |(byte_idx, _)| byte_idx);
    Ok(start + byte_delta)
}

#[cfg(test)]
fn ruff_byte_offset(
    data: &[u8],
    starts: &[usize],
    row: usize,
    column: usize,
) -> Result<usize, String> {
    ruff_byte_offset_raw(data, starts, row, column).map_err(|err| match err {
        RuffOffsetError::ZeroRow => String::from("ruff row must be >= 1"),
        RuffOffsetError::RowOutOfRange(r) => {
            format_error(format_args!("ruff row {r} out of range"))
        }
        RuffOffsetError::InvalidUtf8(e) => {
            format_error(format_args!("non-UTF-8 Python source line: {e}"))
        }
    })
}

struct RuffFindingsCollector {
    data_buf: Vec<u8>,
    starts_buf: Vec<usize>,
    json_buf: Vec<u8>,
    err_buf: String,
    findings: BTreeMap<String, usize>,
}

impl RuffFindingsCollector {
    fn new() -> Self {
        Self {
            data_buf: Vec::with_capacity(64 * 1024),
            starts_buf: Vec::with_capacity(2048),
            json_buf: Vec::with_capacity(256),
            err_buf: String::with_capacity(128),
            findings: BTreeMap::new(),
        }
    }

    pub(crate) fn process_file(
        &mut self,
        root: &Path,
        filename: &str,
        records: &[&serde_json::Value],
    ) -> Result<(), String> {
        let path = Path::new(filename);
        let relative = path
            .strip_prefix(root)
            .map_err(|err| {
                format_error(format_args!(
                    "ruff file {filename} outside {}: {err}",
                    root.display()
                ))
            })?
            .to_string_lossy();
        self.data_buf.clear();
        if self.data_buf.capacity() > MAX_SCRATCH_BYTES {
            self.data_buf.shrink_to(MAX_SCRATCH_BYTES);
        }
        let file = fs::File::open(path).map_err(|err| {
            format_error(format_args!("failed to read {}: {err}", path.display()))
        })?;
        file.take(MAX_GATE_FILE_BYTES + 1)
            .read_to_end(&mut self.data_buf)
            .map_err(|err| {
                format_error(format_args!("failed to read {}: {err}", path.display()))
            })?;
        if self.data_buf.len() as u64 > MAX_GATE_FILE_BYTES {
            return Err(format_error(format_args!(
                "file {} exceeds {} byte cap",
                path.display(),
                MAX_GATE_FILE_BYTES
            )));
        }
        self.starts_buf.clear();
        if self.starts_buf.capacity() > MAX_SCRATCH_LINES {
            self.starts_buf.shrink_to(MAX_SCRATCH_LINES);
        }
        self.starts_buf
            .push(if self.data_buf.starts_with(b"\xef\xbb\xbf") {
                3
            } else {
                0
            });
        let mut idx = 0_usize;
        while idx < self.data_buf.len() {
            if self.data_buf[idx] == b'\r' {
                if idx + 1 < self.data_buf.len() && self.data_buf[idx + 1] == b'\n' {
                    idx += 2;
                } else {
                    idx += 1;
                }
                self.starts_buf.push(idx);
            } else if self.data_buf[idx] == b'\n' {
                idx += 1;
                self.starts_buf.push(idx);
            } else {
                idx += 1;
            }
        }
        for &diag in records {
            let Some(code) = diag.get("code").and_then(serde_json::Value::as_str) else {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(&mut self.err_buf, "ruff diagnostic missing code: {diag}").unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            };
            let Some(loc) = diag.get("location") else {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(
                    &mut self.err_buf,
                    "ruff diagnostic missing location: {diag}"
                )
                .unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            };
            let Some(end_loc) = diag.get("end_location") else {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(
                    &mut self.err_buf,
                    "ruff diagnostic missing end_location: {diag}"
                )
                .unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            };
            let start = match ruff_byte_offset_raw(
                &self.data_buf,
                &self.starts_buf,
                loc["row"].as_u64().unwrap_or(0) as usize,
                loc["column"].as_u64().unwrap_or(0) as usize,
            ) {
                Ok(off) => off,
                Err(err) => {
                    self.err_buf.clear();
                    if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                        self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    }
                    match err {
                        RuffOffsetError::ZeroRow => {
                            self.err_buf.push_str("ruff row must be >= 1");
                        }
                        RuffOffsetError::RowOutOfRange(r) => {
                            write!(&mut self.err_buf, "ruff row {r} out of range").unwrap_or(());
                        }
                        RuffOffsetError::InvalidUtf8(e) => {
                            write!(&mut self.err_buf, "non-UTF-8 Python source line: {e}")
                                .unwrap_or(());
                        }
                    }
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            let end = match ruff_byte_offset_raw(
                &self.data_buf,
                &self.starts_buf,
                end_loc["row"].as_u64().unwrap_or(0) as usize,
                end_loc["column"].as_u64().unwrap_or(0) as usize,
            ) {
                Ok(off) => off,
                Err(err) => {
                    self.err_buf.clear();
                    if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                        self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    }
                    match err {
                        RuffOffsetError::ZeroRow => {
                            self.err_buf.push_str("ruff row must be >= 1");
                        }
                        RuffOffsetError::RowOutOfRange(r) => {
                            write!(&mut self.err_buf, "ruff row {r} out of range").unwrap_or(());
                        }
                        RuffOffsetError::InvalidUtf8(e) => {
                            write!(&mut self.err_buf, "non-UTF-8 Python source line: {e}")
                                .unwrap_or(());
                        }
                    }
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            let row = OracleFindingRef {
                rule: code,
                file: relative.as_ref(),
                start,
                end,
            };
            self.json_buf.clear();
            if self.json_buf.capacity() > MAX_SCRATCH_BYTES {
                self.json_buf.shrink_to(MAX_SCRATCH_BYTES);
            }
            if let Err(err) = serde_json::to_writer(&mut self.json_buf, &row) {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(&mut self.err_buf, "{err}").unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            }
            let line_str = match std::str::from_utf8(&self.json_buf) {
                Ok(s) => s,
                Err(err) => {
                    self.err_buf.clear();
                    if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                        self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    }
                    write!(&mut self.err_buf, "{err}").unwrap_or(());
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            if let Some(count) = self.findings.get_mut(line_str) {
                *count += 1;
            } else {
                match String::from_utf8(std::mem::take(&mut self.json_buf)) {
                    Ok(owned_line) => {
                        self.findings.insert(owned_line, 1);
                    }
                    Err(err) => {
                        self.err_buf.clear();
                        if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                        }
                        write!(&mut self.err_buf, "{err}").unwrap_or(());
                        return Err(std::mem::take(&mut self.err_buf));
                    }
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn native_ruff_findings(
    binary: &Path,
    root: &Path,
    file_list: &Path,
    rules: &BTreeSet<String>,
    target: &str,
) -> Result<BTreeMap<String, usize>, String> {
    let select: Vec<&str> = rules.iter().map(String::as_str).collect();
    let resolved_list = file_list
        .canonicalize()
        .unwrap_or_else(|_| file_list.to_path_buf());
    let mut at_list = String::with_capacity(64);
    write!(&mut at_list, "@{}", resolved_list.display()).unwrap_or(());
    let proc_out = Command::new(binary)
        .args([
            "check",
            "--isolated",
            "--no-cache",
            "--output-format",
            "json",
            "--target-version",
            target,
            "--select",
            &select.join(","),
            "--",
            &at_list,
        ])
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("failed to run ruff: {err}")))?;
    let rc = proc_out.status.code().unwrap_or(2);
    if rc != 0 && rc != 1 {
        return Err(format_error(format_args!(
            "Ruff failed ({rc}): {}",
            String::from_utf8_lossy(&proc_out.stderr)
        )));
    }
    let diagnostics: Vec<serde_json::Value> = serde_json::from_slice(&proc_out.stdout)
        .map_err(|err| format_error(format_args!("invalid Ruff JSON output: {err}")))?;

    let mut by_file: BTreeMap<&str, Vec<&serde_json::Value>> = BTreeMap::new();
    for diag in &diagnostics {
        if let Some(filename) = diag.get("filename").and_then(serde_json::Value::as_str) {
            by_file.entry(filename).or_default().push(diag);
        }
    }
    let mut collector = RuffFindingsCollector::new();
    for (filename, records) in by_file {
        collector.process_file(root, filename, &records)?;
    }
    Ok(collector.findings)
}

pub(crate) fn counter_subtract<'a>(
    lhs: &'a BTreeMap<String, usize>,
    rhs: &BTreeMap<String, usize>,
) -> BTreeMap<&'a str, usize> {
    let mut out = BTreeMap::new();
    for (k, &v) in lhs {
        if let Some(&r) = rhs.get(k) {
            if v > r {
                out.insert(k.as_str(), v - r);
            }
        } else if v > 0 {
            out.insert(k.as_str(), v);
        }
    }
    out
}

pub(crate) fn counter_subtract_borrowed<'a>(
    lhs: &BTreeMap<&'a str, usize>,
    rhs: &BTreeMap<&str, usize>,
) -> BTreeMap<&'a str, usize> {
    let mut out = BTreeMap::new();
    for (&k, &v) in lhs {
        if let Some(&r) = rhs.get(k) {
            if v > r {
                out.insert(k, v - r);
            }
        } else if v > 0 {
            out.insert(k, v);
        }
    }
    out
}

struct OracleWriter {
    out: BufWriter<fs::File>,
}

impl OracleWriter {
    fn new(file: fs::File) -> Self {
        Self {
            out: BufWriter::new(file),
        }
    }

    pub(crate) fn write_repeated(&mut self, line: &str, count: usize) -> std::io::Result<()> {
        for _ in 0..count {
            writeln!(self.out, "{line}")?;
        }
        Ok(())
    }

    pub(crate) fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

/// Inputs for expanding an adjudicated Ruff oracle via native Ruff selection delta.
pub(crate) struct RuffOracleInputs<'a> {
    pack: &'a Path,
    request_path: &'a Path,
    root: &'a Path,
    file_list: &'a Path,
    legacy_path: &'a Path,
    output: &'a Path,
    dedup: bool,
}

pub(crate) fn extend_ruff_oracle_with<F>(
    inputs: &RuffOracleInputs<'_>,
    binary: &Path,
    mut native_fn: F,
) -> Result<usize, String>
where
    F: FnMut(
        &Path,
        &Path,
        &Path,
        &BTreeSet<String>,
        &str,
    ) -> Result<BTreeMap<String, usize>, String>,
{
    let RuffOracleInputs {
        pack,
        request_path,
        root,
        file_list,
        legacy_path,
        output,
        dedup,
    } = *inputs;
    let manifest_raw = read_bounded_string(&pack.join("benchmark.toml")).map_err(|err| {
        format_error(format_args!(
            "failed to read {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let manifest: toml::Table = toml::from_str(&manifest_raw).map_err(|err| {
        format_error(format_args!(
            "invalid {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let expected_shas: Vec<&str> = manifest
        .get("sha256")
        .and_then(toml::Value::as_array)
        .map(|arr| arr.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    let version = manifest
        .get("version")
        .and_then(toml::Value::as_str)
        .unwrap_or("unknown");
    let actual_sha = sha256_file_hex(binary)?;
    if !expected_shas.iter().any(|sha| *sha == actual_sha) {
        return Err(format_error(format_args!(
            "Install the Ruff {version} binary pinned by {}/benchmark.toml",
            pack.display()
        )));
    }

    let request_raw = read_bounded_string(request_path)?;
    let request: serde_json::Value = serde_json::from_str(&request_raw).map_err(|err| {
        format_error(format_args!(
            "invalid JSON in {}: {err}",
            request_path.display()
        ))
    })?;
    let target = request
        .get("parser_configuration")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("python-target=3.10")
        .strip_prefix("python-target=")
        .unwrap_or("3.10")
        .replace('.', "");

    let mut full = BTreeSet::new();
    if let Some(arr) = manifest.get("defaults").and_then(toml::Value::as_array) {
        full.extend(
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned),
        );
    }
    if let Some(arr) = manifest
        .get("supporting-rules")
        .and_then(toml::Value::as_array)
    {
        full.extend(
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned),
        );
    }
    let mut discovered = BTreeSet::new();
    let rules_dir = pack.join("rules");
    if let Ok(entries) = fs::read_dir(&rules_dir) {
        for entry in entries.flatten() {
            let mut query_path = entry.path();
            query_path.push("query.star");
            if query_path.is_file()
                && let Ok(name) = entry.file_name().into_string()
            {
                discovered.insert(name);
            }
        }
    }
    if full != discovered {
        let diff: Vec<&String> = full.symmetric_difference(&discovered).collect();
        return Err(format_error(format_args!(
            "Pack manifest and query files disagree: {diff:?}"
        )));
    }

    let defaults: BTreeSet<String> = request
        .get("selected_rules")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !defaults.is_subset(&full) {
        let missing: Vec<&String> = defaults.difference(&full).collect();
        return Err(format_error(format_args!(
            "Missing corpus rules in pack: {missing:?}"
        )));
    }

    let mut py_target = String::with_capacity(2 + target.len());
    py_target.push_str("py");
    py_target.push_str(&target);
    let mut old_native = native_fn(binary, root, file_list, &defaults, &py_target)?;
    let mut full_native = native_fn(binary, root, file_list, &full, &py_target)?;
    let legacy_raw = read_bounded_string(legacy_path)?;
    let mut archived: BTreeMap<&str, usize> = BTreeMap::new();
    for line in legacy_raw.lines() {
        if !line.trim().is_empty() {
            *archived.entry(line).or_insert(0) += 1;
        }
    }
    if dedup {
        for v in archived.values_mut() {
            *v = 1;
        }
        for v in old_native.values_mut() {
            *v = 1;
        }
        for v in full_native.values_mut() {
            *v = 1;
        }
    }
    let withdrawn = counter_subtract(&old_native, &full_native);
    let added = counter_subtract(&full_native, &old_native);
    let mut expanded = counter_subtract_borrowed(&archived, &withdrawn);
    for (k, v) in added {
        *expanded.entry(k).or_insert(0) += v;
    }
    let out_file = fs::File::create(output).map_err(|err| {
        format_error(format_args!("failed to create {}: {err}", output.display()))
    })?;
    let mut writer = OracleWriter::new(out_file);
    let write_res: std::io::Result<()> = (|| {
        for (&line, &count) in &expanded {
            writer.write_repeated(line, count)?;
        }
        writer.flush()
    })();
    write_res.map_err(|err| format_error(format_args!("failed writing expanded oracle: {err}")))?;
    Ok(archived.values().sum())
}

pub(crate) fn extend_ruff_oracle(inputs: &RuffOracleInputs<'_>) -> Result<usize, String> {
    let binary = which_binary("ruff").ok_or_else(|| {
        format_error(format_args!(
            "Install the Ruff binary pinned by {}/benchmark.toml",
            inputs.pack.display()
        ))
    })?;
    extend_ruff_oracle_with(inputs, &binary, native_ruff_findings)
}

// ---------------------------------------------------------------------------
// Oracle / finding line comparison & incremental helpers
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RuleOnly<'a> {
    #[serde(borrow)]
    rule: Cow<'a, str>,
}

#[cfg(test)]
pub(crate) fn count_lines(lines: &[String], dedup: bool) -> BTreeMap<&str, usize> {
    let mut map = BTreeMap::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let key = line.as_str();
        if dedup {
            map.insert(key, 1);
        } else {
            *map.entry(key).or_insert(0) += 1;
        }
    }
    map
}

pub(crate) fn count_str_lines<'a>(lines: &[&'a str], dedup: bool) -> BTreeMap<&'a str, usize> {
    let mut map = BTreeMap::new();
    for &line in lines {
        if line.trim().is_empty() {
            continue;
        }
        if dedup {
            map.insert(line, 1);
        } else {
            *map.entry(line).or_insert(0) += 1;
        }
    }
    map
}

pub(crate) fn top_rules(diff: &BTreeMap<&str, usize>) -> Vec<(String, usize)> {
    let mut by_rule: BTreeMap<Cow<'_, str>, usize> = BTreeMap::new();
    for (&line, &count) in diff {
        let rule = match serde_json::from_str::<RuleOnly<'_>>(line) {
            Ok(parsed) => parsed.rule,
            Err(_) => Cow::Borrowed("<unknown>"),
        };
        *by_rule.entry(rule).or_insert(0) += count;
    }
    let mut items: Vec<(Cow<'_, str>, usize)> = by_rule.into_iter().collect();
    items.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(5);
    items
        .into_iter()
        .map(|(rule, count)| (rule.into_owned(), count))
        .collect()
}

pub(crate) fn compare_finding_maps(
    c_act: &BTreeMap<&str, usize>,
    c_ora: &BTreeMap<&str, usize>,
) -> OracleComparison {
    let missing_map = counter_subtract_borrowed(c_ora, c_act);
    let extra_map = counter_subtract_borrowed(c_act, c_ora);
    OracleComparison {
        oracle_count: c_ora.values().sum(),
        actual_count: c_act.values().sum(),
        exact_match: c_act == c_ora,
        missing: missing_map.values().sum(),
        extra: extra_map.values().sum(),
        missing_top: top_rules(&missing_map),
        extra_top: top_rules(&extra_map),
    }
}

#[cfg(test)]
pub(crate) fn compare_finding_lines(
    actual_lines: &[String],
    oracle_lines: &[String],
    dedup: bool,
) -> OracleComparison {
    let c_act = count_lines(actual_lines, dedup);
    let c_ora = count_lines(oracle_lines, dedup);
    compare_finding_maps(&c_act, &c_ora)
}

pub(crate) fn compare_finding_slices(
    actual_lines: &[&str],
    oracle_lines: &[&str],
    dedup: bool,
) -> OracleComparison {
    let c_act = count_str_lines(actual_lines, dedup);
    let c_ora = count_str_lines(oracle_lines, dedup);
    compare_finding_maps(&c_act, &c_ora)
}

pub(crate) fn compare_oracle(
    actual_path: &Path,
    oracle_path: &Path,
    dedup: bool,
) -> Result<OracleComparison, String> {
    let actual_raw = read_bounded_string(actual_path)?;
    let oracle_raw = read_bounded_string(oracle_path)?;
    let actual: Vec<&str> = actual_raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    let oracle: Vec<&str> = oracle_raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    Ok(compare_finding_slices(&actual, &oracle, dedup))
}

fn publication_entry(line: Option<&str>) -> String {
    match line {
        None => String::from("<end of stream>"),
        Some(line) => match line.strip_suffix('\n') {
            Some(trimmed) => trimmed.to_owned(),
            None => {
                let mut out = String::with_capacity(line.len() + 13);
                out.push_str(line);
                out.push_str(" (no newline)");
                out
            }
        },
    }
}

/// Compare complete JSONL records, retaining duplicates and even the final newline.
pub(crate) fn compare_publications(actual: &str, expected: &str) -> Result<(), String> {
    let mut actual_iter = actual.split_inclusive('\n');
    let mut expected_iter = expected.split_inclusive('\n');
    let mut index = 0_usize;
    let mut mismatch: Option<(usize, Option<&str>, Option<&str>)> = None;
    loop {
        match (actual_iter.next(), expected_iter.next()) {
            (None, None) => break,
            (Some(a), Some(b)) if a == b => index += 1,
            (a, b) => {
                mismatch = Some((index, a, b));
                break;
            }
        }
    }
    if let Some((idx, a, b)) = mismatch {
        return Err(format_error(format_args!(
            "unsorted publication mismatch at index {idx} (zero-based): actual={} expected={}",
            publication_entry(a),
            publication_entry(b)
        )));
    }
    Ok(())
}

pub(crate) fn read_publication(path: &Path) -> Result<String, String> {
    read_bounded_string(path)
}

pub(crate) fn check_publication_digest(
    label: &str,
    stream: &str,
    reported: &str,
) -> (String, Option<String>) {
    let digest = sha256_bytes_hex(stream.as_bytes());
    let mismatch = if digest != reported {
        Some(format_error(format_args!(
            "{label}: unsorted SHA-256 mismatch: dump={digest} summary={reported}"
        )))
    } else {
        None
    };
    (digest, mismatch)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RefusalLine {
    Obj { file: Option<serde_json::Value> },
    Other(serde::de::IgnoredAny),
}

pub(crate) fn load_expected_oxlint_refused_files(path: &Path) -> Result<BTreeSet<String>, String> {
    let raw = read_bounded_string(path).map_err(|err| {
        format_error(format_args!(
            "failed to read oxlint refusal fixture {}: {err}",
            path.display()
        ))
    })?;
    let mut expected = BTreeSet::new();
    let mut err_buf = String::with_capacity(128);
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: RefusalLine = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "malformed JSON in {} line {}: {err}",
                    path.display(),
                    idx + 1
                )
                .unwrap_or(());
                return Err(err_buf);
            }
        };
        match parsed {
            RefusalLine::Obj {
                file: Some(serde_json::Value::String(file)),
            } => {
                expected.insert(file);
            }
            RefusalLine::Obj { file } => {
                drop(file);
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "missing \"file\" field in {} line {}",
                    path.display(),
                    idx + 1
                )
                .unwrap_or(());
                return Err(err_buf);
            }
            RefusalLine::Other(_) => {
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "missing \"file\" field in {} line {}",
                    path.display(),
                    idx + 1
                )
                .unwrap_or(());
                return Err(err_buf);
            }
        }
    }
    Ok(expected)
}

pub(crate) fn snapshot_warm_caches(cache_dir: &Path) -> BTreeSet<String> {
    let mut snap = BTreeSet::new();
    if let Ok(entries) = fs::read_dir(cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("ryocache")
                && let Ok(name) = entry.file_name().into_string()
            {
                snap.insert(name);
            }
        }
    }
    snap
}

/// Independently derive the canonical sorted, deduplicated workload file list from the
/// filesystem, files-list, request JSON, or Tastemaker pack JSON in the parent gate.
pub(crate) fn discover_expected_workload_files(
    cfg: &TargetConfig,
    repo_root: &Path,
    evidence_root: Option<&Path>,
) -> Result<Vec<String>, String> {
    let is_mixed = matches!(cfg.mode.as_str(), "mixed-single" | "mixed-batch");
    let mut files = if let Some(ref files_rel) = cfg.files_rel {
        let root = evidence_root
            .ok_or_else(|| format_error(format_args!("evidence root missing for {files_rel}")))?;
        let list_path = root.join(files_rel);
        let mut listed = crate::load_files_list(repo_root, &list_path)?;
        if is_mixed {
            listed.retain(|file| {
                matches!(
                    Path::new(file).extension().and_then(|ext| ext.to_str()),
                    Some("py" | "pyi" | "rs")
                )
            });
        }
        listed
    } else if let Some(ref request_rel) = cfg.request_rel
        && let Some(root) = evidence_root
        && let Some(req) = crate::load_request_json(Some(&root.join(request_rel)))?
        && !req.files.is_empty()
    {
        let mut listed = req.files;
        if is_mixed {
            listed.retain(|file| {
                matches!(
                    Path::new(file).extension().and_then(|ext| ext.to_str()),
                    Some("py" | "pyi" | "rs")
                )
            });
        }
        listed
    } else if cfg.mode == "tastemaker"
        && let Some(ref tm_rel) = cfg.tastemaker_pack_rel
        && let Some(root) = evidence_root
        && root.join(tm_rel).is_file()
    {
        crate::load_tastemaker_pack_files(&root.join(tm_rel))?
    } else {
        let exts: &[&str] = match cfg.mode.as_str() {
            "python" => &["py", "pyi"],
            "rust" | "tastemaker" => &["rs"],
            "typescript" => &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"],
            "mixed-single" | "mixed-batch" => &["py", "pyi", "rs"],
            other => {
                let lang = crate::all_packs::parse_single_pack_mode(other)
                    .ok_or_else(|| format_error(format_args!("unknown target mode `{other}`")))?;
                crate::all_packs::spec_for(lang).extensions
            }
        };
        crate::walk_matching_files(repo_root, cfg.subdir.as_deref().map(Path::new), exts)?
    };
    crate::ensure_unique_paths(files.iter().map(String::as_str))?;
    files.sort_unstable();
    Ok(files)
}

pub(crate) fn pick_inventory_incremental_file(
    expected_files: &[String],
    repo_root: &Path,
) -> Option<String> {
    let mut chosen: Option<&str> = None;
    let mut fallback: Option<&str> = None;
    let mut text_buf = String::with_capacity(16_384);
    for rel in expected_files {
        if crate::incremental_comment_for(rel).is_none() {
            continue;
        }
        let full = repo_root.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_GATE_FILE_BYTES {
            continue;
        }
        let Ok(file) = fs::File::open(&full) else {
            continue;
        };
        text_buf.clear();
        if file
            .take(MAX_GATE_FILE_BYTES + 1)
            .read_to_string(&mut text_buf)
            .is_err()
        {
            continue;
        }
        if (1..=16_384).contains(&text_buf.len()) {
            chosen = Some(rel.as_str());
            break;
        }
        if fallback.is_none() {
            fallback = Some(rel.as_str());
        }
    }
    chosen.or(fallback).map(ToOwned::to_owned)
}

#[derive(Deserialize)]
struct FindingFileEnd<'a> {
    #[serde(borrow)]
    file: Cow<'a, str>,
    #[serde(default)]
    end: usize,
}

pub(crate) fn pick_incremental_file(
    cold_jsonl: &Path,
    repo_root: &Path,
    expected_files_set: &BTreeSet<&str>,
) -> Option<String> {
    let content = read_bounded_string(cold_jsonl).ok()?;
    let mut max_end_by_file: BTreeMap<&str, usize> = BTreeMap::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(rec) = serde_json::from_str::<FindingFileEnd<'_>>(line) else {
            continue;
        };
        if let Some(&canonical_rel) = expected_files_set.get(rec.file.as_ref())
            && crate::incremental_comment_for(canonical_rel).is_some()
        {
            let entry = max_end_by_file.entry(canonical_rel).or_insert(0);
            if rec.end > *entry {
                *entry = rec.end;
            }
        }
    }
    let mut tier1: Option<&str> = None;
    let mut tier2: Option<&str> = None;
    let mut tier3: Option<&str> = None;
    let mut text_buf = String::with_capacity(16_384);
    for (rel, max_end) in max_end_by_file {
        let full = repo_root.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_GATE_FILE_BYTES {
            continue;
        }
        let Ok(file) = fs::File::open(&full) else {
            continue;
        };
        text_buf.clear();
        if file
            .take(MAX_GATE_FILE_BYTES + 1)
            .read_to_string(&mut text_buf)
            .is_err()
        {
            continue;
        }
        let size = text_buf.len();
        let eof_safe = text_buf.ends_with('\n') && max_end < size;
        if eof_safe && (1..=16_384).contains(&size) {
            tier1 = Some(rel);
            break;
        }
        if eof_safe && tier2.is_none() {
            tier2 = Some(rel);
        }
        if tier3.is_none() {
            tier3 = Some(rel);
        }
    }
    tier1.or(tier2).or(tier3).map(ToOwned::to_owned)
}

pub(crate) fn parse_canonical_dump_lines<'a>(
    path: &Path,
    text: &'a str,
    label: &str,
) -> Result<Vec<&'a str>, String> {
    let mut lines = Vec::with_capacity(64);
    let mut err_buf = String::with_capacity(128);
    for (idx, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let val: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(err) => {
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "{label}: malformed JSON in {} line {}: {err}",
                    path.display(),
                    idx + 1
                )
                .unwrap_or(());
                return Err(err_buf);
            }
        };
        if val
            .get("file")
            .and_then(serde_json::Value::as_str)
            .is_none()
        {
            err_buf.clear();
            write!(
                &mut err_buf,
                "{label}: {} line {} missing \"file\" string",
                path.display(),
                idx + 1
            )
            .unwrap_or(());
            return Err(err_buf);
        }
        lines.push(line);
    }
    Ok(lines)
}

// ---------------------------------------------------------------------------
// Per-target evaluation
// ---------------------------------------------------------------------------

struct GateRun<'a> {
    binary: &'a Path,
    gate_dir: &'a Path,
    evidence_root: Option<&'a Path>,
    targets_cache: &'a Path,
    py_pack: &'a Path,
    rs_pack: &'a Path,
    ts_pack: &'a Path,
    workers: usize,
    include_1w: bool,
    include_incremental: bool,
    incremental_scope: &'a str,
    work_dir: &'a Path,
    multiworker_wall_scale: f64,
    single_wall_scale: f64,
}

impl GateRun<'_> {
    pub(crate) fn ensure_public_repo(
        &self,
        name: &str,
        url: &str,
        rev: &str,
    ) -> Result<PathBuf, String> {
        ensure_public_repo(name, url, rev, self.targets_cache)
    }

    pub(crate) fn evaluate_target(
        &self,
        name: &str,
        cfg: &TargetConfig,
        mut run_child: impl FnMut(&Path, &[String]) -> Result<ChildRun, String>,
    ) -> Result<(Vec<GateRow>, Vec<String>), String> {
        let GateRun {
            binary,
            gate_dir,
            evidence_root,
            targets_cache,
            py_pack,
            rs_pack,
            ts_pack,
            workers,
            include_1w,
            include_incremental,
            incremental_scope,
            work_dir,
            multiworker_wall_scale,
            single_wall_scale,
        } = *self;
        let (mut args_buf, mut oracle_path) = build_base_args(
            cfg,
            evidence_root,
            targets_cache,
            py_pack,
            rs_pack,
            ts_pack,
            work_dir,
        )?;
        let base_len = args_buf.len();
        let repo_path = resolve_repo_path(cfg, evidence_root, targets_cache)?;
        let expected_files = discover_expected_workload_files(cfg, &repo_path, evidence_root)?;
        let expected_files_count = expected_files.len();
        let expected_selected_paths_sha256 =
            crate::sha256_sorted_paths(expected_files.iter().map(String::as_str));
        let expected_files_set: BTreeSet<&str> =
            expected_files.iter().map(String::as_str).collect();
        let mut failures = Vec::with_capacity(8);
        let mut rows = Vec::with_capacity(4);

        let dump_10w = work_dir.join(format_error(format_args!("{name}_{workers}w.jsonl")));
        let publication = work_dir.join(format_error(format_args!(
            "{name}_{workers}w.unsorted.jsonl"
        )));
        let cache_dir = work_dir.join(format_error(format_args!("cache_{name}")));
        drop(fs::remove_dir_all(&cache_dir));

        let result = (|| -> Result<(), String> {
            // 1. Cold N-worker run.
            args_buf.truncate(base_len);
            args_buf.extend([
                String::from("--workers"),
                workers.to_string(),
                String::from("--cache-dir"),
                cache_dir.display().to_string(),
                String::from("--dump-jsonl"),
                dump_10w.display().to_string(),
                String::from("--dump-unsorted-jsonl"),
                publication.display().to_string(),
            ]);
            let r_cold = run_child(binary, &args_buf)?;
            if r_cold.rc != 0 {
                failures.push(format_error(format_args!(
                    "{name} cold {workers}w exited {}: {}",
                    r_cold.rc,
                    r_cold.stderr.trim()
                )));
                return Ok(());
            }
            let cold_label = format_error(format_args!("{name} cold {workers}w"));
            let p_cold = parse_summary(&r_cold.stdout, &cold_label)?;
            let cold_wall_s = p_cold.wall_ms / 1000.0;
            let cold_cpu_s = p_cold.cpu_ms / 1000.0;
            let cold_rss_mb = p_cold.peak_rss_mb;

            if let Some(ref err) = p_cold.refused_error {
                failures.push(format_error(format_args!("{name}: refused_error={err:?}")));
            }
            if let Some(ref rel) = cfg.oxlint_input_errors {
                match load_expected_oxlint_refused_files(&gate_dir.join(rel)) {
                    Ok(expected_refused) => {
                        let actual_set: BTreeSet<&str> =
                            p_cold.refused_files.iter().map(String::as_str).collect();
                        let expected_set: BTreeSet<&str> =
                            expected_refused.iter().map(String::as_str).collect();
                        let unexpected: Vec<&str> =
                            actual_set.difference(&expected_set).copied().collect();
                        let missing_expected: Vec<&str> =
                            expected_set.difference(&actual_set).copied().collect();
                        let max_total =
                            expected_refused.len().saturating_add(cfg.max_refused_files);
                        if unexpected.len() > cfg.max_refused_files
                            || p_cold.tally_refused_files > max_total
                            || p_cold.tally_refused > max_total
                        {
                            failures.push(format_error(format_args!(
                                "{name}: unexpected refusals beyond oxlint fixture: unexpected={} (max {}, paths={unexpected:?}) total={}/{} (max {max_total})",
                                unexpected.len(),
                                cfg.max_refused_files,
                                p_cold.tally_refused_files,
                                p_cold.tally_refused,
                            )));
                        }
                        if !missing_expected.is_empty() {
                            failures.push(format_error(format_args!(
                                "{name}: missing expected oxlint refusals: count={} (paths={missing_expected:?})",
                                missing_expected.len(),
                            )));
                        }
                    }
                    Err(err) => failures.push(format_error(format_args!("{name}: {err}"))),
                }
            } else if p_cold.tally_refused_files > cfg.max_refused_files
                || p_cold.tally_refused > cfg.max_refused_files
            {
                failures.push(format_error(format_args!(
                    "{name}: unexpected refusals tally_refused_files={} tally_refused={} (expected <= {})",
                    p_cold.tally_refused_files, p_cold.tally_refused, cfg.max_refused_files
                )));
            }
            let empty_paths_sha256 = crate::sha256_sorted_paths(std::iter::empty::<&str>());
            if p_cold.files_listed != expected_files_count
                || p_cold.files_selected != expected_files_count
                || p_cold.selected_paths_sha256 != expected_selected_paths_sha256
                || p_cold.live_paths_sha256 != expected_selected_paths_sha256
                || p_cold.replayed_paths_sha256 != empty_paths_sha256
            {
                failures.push(format_error(format_args!(
                    "{name} cold {workers}w: workload selection mismatch against parent inventory: files_listed={}/{expected_files_count} files_selected={}/{expected_files_count} selected_paths_sha256={} live_paths_sha256={} replayed_paths_sha256={} expected={}",
                    p_cold.files_listed,
                    p_cold.files_selected,
                    &p_cold.selected_paths_sha256[..p_cold.selected_paths_sha256.len().min(16)],
                    &p_cold.live_paths_sha256[..p_cold.live_paths_sha256.len().min(16)],
                    &p_cold.replayed_paths_sha256[..p_cold.replayed_paths_sha256.len().min(16)],
                    &expected_selected_paths_sha256[..expected_selected_paths_sha256.len().min(16)],
                )));
            }
            if p_cold.files_selected != p_cold.files_listed
                || p_cold.cache_replayed != 0
                || p_cold.tally_files != expected_files_count
            {
                failures.push(format_error(format_args!(
                    "{name} cold {workers}w: incomplete cold execution tally_files={} cache_replayed={} files_selected={} files_listed={} expected={expected_files_count}",
                    p_cold.tally_files,
                    p_cold.cache_replayed,
                    p_cold.files_selected,
                    p_cold.files_listed
                )));
            }
            if p_cold.unknowns > cfg.max_unknowns {
                failures.push(format_error(format_args!(
                    "{name}: unknowns={} (expected <= {})",
                    p_cold.unknowns, cfg.max_unknowns
                )));
            }
            if p_cold.unread != 0 {
                failures.push(format_error(format_args!(
                    "{name}: unread={} (expected 0)",
                    p_cold.unread
                )));
            }
            if let Some(expected_rules) = cfg.expected_rules
                && p_cold.rules_loaded != expected_rules
            {
                failures.push(format_error(format_args!(
                    "{name}: rules_loaded={} (expected {expected_rules})",
                    p_cold.rules_loaded
                )));
            }

            let cold_stream = read_publication(&publication)?;
            let (cold_digest, cold_digest_err) =
                check_publication_digest(&cold_label, &cold_stream, &p_cold.sha256_unsorted);
            if let Some(err) = cold_digest_err {
                failures.push(err);
            }
            if let Some(expected) = &cfg.sha256_unsorted
                && cold_digest != *expected
            {
                failures.push(format_error(format_args!(
                    "{cold_label}: unsorted oracle SHA-256 mismatch: actual={cold_digest} expected={expected}"
                )));
            }
            if let Some(rel) = &cfg.unsorted_oracle_rel {
                let result = evidence_root
                    .ok_or_else(|| String::from("evidence root missing"))
                    .and_then(|root| read_publication(&root.join(rel)))
                    .and_then(|oracle| compare_publications(&cold_stream, &oracle));
                if let Err(err) = result {
                    failures.push(format_error(format_args!(
                        "{cold_label} vs oracle {rel}: {err}"
                    )));
                }
            }

            let cold_wall_budget = cfg.max_cold_10w_wall_s * multiworker_wall_scale;
            let cold_rss_budget = cfg.max_cold_10w_rss_mb;
            let mut cold_ok = true;
            if cold_rss_mb <= 0.0 {
                cold_ok = false;
                failures.push(format_error(format_args!(
                    "{name} cold {workers}w: unavailable peak_rss_mb telemetry ({cold_rss_mb:.1} MB)"
                )));
            }
            if cold_wall_s > cold_wall_budget {
                cold_ok = false;
                failures.push(format_error(format_args!(
                    "{name} cold {workers}w wall {cold_wall_s:.3}s > budget {cold_wall_budget:.3}s"
                )));
            }
            if cold_rss_mb > cold_rss_budget {
                cold_ok = false;
                failures.push(format_error(format_args!(
                    "{name} cold {workers}w RSS {cold_rss_mb:.1} MB > budget {cold_rss_budget:.1} MB"
                )));
            }

            let cold_workers = p_cold.effective_workers;
            rows.push(GateRow {
                target: name.to_owned(),
                pass: format_error(format_args!("cold {workers}w")),
                files: p_cold.files_listed,
                rules: p_cold.rules_loaded,
                parity: String::from("pending"),
                wall_s: cold_wall_s,
                wall_budget_s: cold_wall_budget,
                cpu_s: cold_cpu_s,
                process_wall_s: p_cold.proc_wall_s.max(r_cold.proc_wall_s),
                process_cpu_s: p_cold.proc_cpu_s,
                rss_mb: cold_rss_mb,
                rss_budget_mb: cold_rss_budget,
                det: String::from("base"),
                effective_workers: Some(cold_workers),
                sha256_all: Some(p_cold.sha256_all),
                sha256_unsorted: cold_digest,
                unknowns: Some(p_cold.unknowns),
                unread: Some(p_cold.unread),
                ok: cold_ok && failures.is_empty(),
                oracle: None,
                inc_meta: None,
                refused_files: Some(p_cold.tally_refused_files),
                refused: Some(p_cold.tally_refused),
            });

            // 2. Warm-cache N-worker run in a fresh child process.
            args_buf.truncate(base_len);
            args_buf.extend([
                String::from("--workers"),
                workers.to_string(),
                String::from("--cache-dir"),
                cache_dir.display().to_string(),
            ]);
            let r_warm = run_child(binary, &args_buf)?;
            if r_warm.rc != 0 {
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w exited {}: {}",
                    r_warm.rc,
                    r_warm.stderr.trim()
                )));
                return Ok(());
            }
            let warm_label = format_error(format_args!("{name} warm {workers}w"));
            let p_warm = parse_summary(&r_warm.stdout, &warm_label)?;
            let warm_wall_s = p_warm.wall_ms / 1000.0;
            let warm_cpu_s = p_warm.cpu_ms / 1000.0;
            let warm_rss_mb = p_warm.peak_rss_mb;
            let cold_sha256_all = rows[0].sha256_all.as_deref().unwrap_or("");
            let warm_det = p_warm.rules_loaded == p_cold.rules_loaded
                && p_warm.files_listed == expected_files_count
                && p_warm.files_selected == expected_files_count
                && p_warm.selected_paths_sha256 == expected_selected_paths_sha256
                && p_warm.selected_paths_sha256 == p_cold.selected_paths_sha256
                && p_warm.rows_emitted == p_cold.rows_emitted
                && p_warm.sha256_all == cold_sha256_all
                && p_warm.sha256_dedup == p_cold.sha256_dedup
                && p_warm.unknowns == p_cold.unknowns
                && p_warm.unknowns <= cfg.max_unknowns
                && p_warm.unread == 0
                && p_warm.tally_refused_files == p_cold.tally_refused_files
                && p_warm.tally_refused == p_cold.tally_refused
                && p_warm.refused_files == p_cold.refused_files
                && p_warm.refused_error.is_none();
            let cold_digest_ref = rows[0].sha256_unsorted.as_str();
            let warm_order = p_warm.sha256_unsorted == cold_digest_ref;
            if !warm_order {
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w: unsorted SHA-256 mismatch: warm={} cold={cold_digest_ref}",
                    p_warm.sha256_unsorted
                )));
            }
            let warm_cache_hit = p_warm.files_listed == expected_files_count
                && p_warm.files_selected == expected_files_count
                && p_warm.selected_paths_sha256 == expected_selected_paths_sha256
                && p_warm.selected_paths_sha256 == p_cold.selected_paths_sha256
                && p_warm.tally_files == 0
                && p_warm.tally_evaluated == 0
                && p_warm.live_paths_sha256 == empty_paths_sha256
                && p_warm.replayed_paths_sha256 == expected_selected_paths_sha256
                && p_warm.cache_replayed == expected_files_count
                && p_warm.warm_cache_loaded.is_some_and(|n| n > 0)
                && p_warm.warm_cache_created == Some(0);
            let mut warm_ok = warm_order;
            if p_warm.selected_paths_sha256 != expected_selected_paths_sha256
                || p_warm.selected_paths_sha256 != p_cold.selected_paths_sha256
            {
                warm_ok = false;
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w selected_paths_sha256 mismatch: warm={} cold={} expected={}",
                    &p_warm.selected_paths_sha256[..p_warm.selected_paths_sha256.len().min(16)],
                    &p_cold.selected_paths_sha256[..p_cold.selected_paths_sha256.len().min(16)],
                    &expected_selected_paths_sha256[..expected_selected_paths_sha256.len().min(16)],
                )));
            }
            if !warm_det {
                warm_ok = false;
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w determinism mismatch: warm=({}, {}, refused={}/{}) vs cold=({}, {}, refused={}/{})",
                    p_warm.rows_emitted,
                    &p_warm.sha256_all[..p_warm.sha256_all.len().min(16)],
                    p_warm.tally_refused_files,
                    p_warm.tally_refused,
                    p_cold.rows_emitted,
                    &cold_sha256_all[..cold_sha256_all.len().min(16)],
                    p_cold.tally_refused_files,
                    p_cold.tally_refused
                )));
            }
            if !warm_cache_hit {
                warm_ok = false;
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w cache miss: tally_files={} tally_evaluated={} cache_replayed={}/{} loaded={:?} created={:?}",
                    p_warm.tally_files,
                    p_warm.tally_evaluated,
                    p_warm.cache_replayed,
                    p_warm.files_listed,
                    p_warm.warm_cache_loaded,
                    p_warm.warm_cache_created,
                )));
            }
            let warm_wall_budget = cfg.max_warm_10w_wall_s * multiworker_wall_scale;
            let warm_rss_budget = cfg.max_warm_10w_rss_mb;
            if warm_rss_mb <= 0.0 {
                warm_ok = false;
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w: unavailable peak_rss_mb telemetry ({warm_rss_mb:.1} MB)"
                )));
            }
            if warm_wall_s > warm_wall_budget {
                warm_ok = false;
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w wall {warm_wall_s:.3}s > budget {warm_wall_budget:.3}s"
                )));
            }
            if warm_rss_mb > warm_rss_budget {
                warm_ok = false;
                failures.push(format_error(format_args!(
                    "{name} warm {workers}w RSS {warm_rss_mb:.1} MB > budget {warm_rss_budget:.1} MB"
                )));
            }

            rows.push(GateRow {
                target: name.to_owned(),
                pass: format_error(format_args!("warm {workers}w")),
                files: p_warm.files_listed,
                rules: p_warm.rules_loaded,
                parity: format_error(format_args!("{} rows", p_warm.rows_emitted)),
                wall_s: warm_wall_s,
                wall_budget_s: warm_wall_budget,
                cpu_s: warm_cpu_s,
                process_wall_s: p_warm.proc_wall_s.max(r_warm.proc_wall_s),
                process_cpu_s: p_warm.proc_cpu_s,
                rss_mb: warm_rss_mb,
                rss_budget_mb: warm_rss_budget,
                det: String::from(if warm_det && warm_order && warm_cache_hit {
                    "100% hit"
                } else {
                    "FAIL"
                }),
                effective_workers: Some(p_warm.effective_workers),
                sha256_all: Some(p_warm.sha256_all),
                sha256_unsorted: p_warm.sha256_unsorted,
                unknowns: Some(p_warm.unknowns),
                unread: Some(p_warm.unread),
                ok: warm_ok,
                oracle: None,
                inc_meta: None,
                refused_files: Some(p_warm.tally_refused_files),
                refused: Some(p_warm.tally_refused),
            });

            // 3. Optional 1-file incremental edit pass.
            if include_incremental {
                let caches_before = snapshot_warm_caches(&cache_dir);
                let dump_inc = work_dir.join(format_error(format_args!(
                    "{name}_inc_{incremental_scope}.jsonl"
                )));
                let chosen_file = pick_incremental_file(&dump_10w, &repo_path, &expected_files_set)
                    .or_else(|| pick_inventory_incremental_file(&expected_files, &repo_path));
                if let Some(expected_edited) = chosen_file {
                    args_buf.truncate(base_len);
                    args_buf.extend([
                        String::from("--workers"),
                        workers.to_string(),
                        String::from("--cache-dir"),
                        cache_dir.display().to_string(),
                        String::from("--incremental-edit-one-file"),
                        String::from("--incremental-scope"),
                        incremental_scope.to_owned(),
                        String::from("--dump-jsonl"),
                        dump_inc.display().to_string(),
                        String::from("--incremental-file"),
                        expected_edited.clone(),
                    ]);
                    let r_inc = run_child(binary, &args_buf)?;
                    if r_inc.rc != 0 {
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope} exited {}: {}",
                            r_inc.rc,
                            r_inc.stderr.trim()
                        )));
                        return Ok(());
                    }
                    let inc_label = format_error(format_args!("{name} inc {incremental_scope}"));
                    let p_inc = parse_summary(&r_inc.stdout, &inc_label)?;
                    let caches_after = snapshot_warm_caches(&cache_dir);
                    let inc_wall_s = p_inc.wall_ms / 1000.0;
                    let inc_cpu_s = p_inc.cpu_ms / 1000.0;
                    let inc_rss_mb = p_inc.peak_rss_mb;
                    let (warm_cache_loaded, warm_cache_created, cache_counts_present) =
                        match (p_inc.warm_cache_loaded, p_inc.warm_cache_created) {
                            (Some(loaded), Some(created)) => (loaded, created, true),
                            _ => (0, 0, false),
                        };
                    let warm_cache_reused = cache_counts_present
                        && warm_cache_loaded >= 1
                        && warm_cache_loaded <= caches_before.len()
                        && warm_cache_created == 0
                        && !caches_before.is_empty()
                        && caches_after == caches_before;

                    let mut inc_ok = true;
                    if !cache_counts_present {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: missing warm_cache_loaded/warm_cache_created in summary"
                        )));
                    }
                    if p_inc.files_listed != expected_files_count {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: files_listed={} expected {expected_files_count}",
                            p_inc.files_listed
                        )));
                    }
                    if p_inc.edited_file.as_deref() != Some(expected_edited.as_str()) {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: edited_file mismatch: got {:?}, expected pinned {:?}",
                            p_inc.edited_file, expected_edited
                        )));
                    }
                    if incremental_scope == "file" {
                        let selected_was_refused = p_cold
                            .refused_files
                            .iter()
                            .any(|r| r == expected_edited.as_str());
                        let expected_refused = usize::from(selected_was_refused);
                        let expected_refused_paths: Vec<&str> = if selected_was_refused {
                            vec![expected_edited.as_str()]
                        } else {
                            Vec::new()
                        };
                        if p_inc.tally_refused_files != expected_refused
                            || p_inc.tally_refused != expected_refused
                            || !p_inc
                                .refused_files
                                .iter()
                                .map(String::as_str)
                                .eq(expected_refused_paths.iter().copied())
                        {
                            inc_ok = false;
                            failures.push(format_error(format_args!(
                                "{name} inc file: refusal mismatch for {:?}: inc=({},{},{:?}) expected=({expected_refused},{expected_refused},{expected_refused_paths:?})",
                                expected_edited,
                                p_inc.tally_refused_files,
                                p_inc.tally_refused,
                                p_inc.refused_files,
                            )));
                        }
                    } else if p_inc.tally_refused_files != p_cold.tally_refused_files
                        || p_inc.tally_refused != p_cold.tally_refused
                        || p_inc.refused_files != p_cold.refused_files
                    {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: refusal mismatch inc=({},{},{:?}) vs cold=({},{},{:?})",
                            p_inc.tally_refused_files,
                            p_inc.tally_refused,
                            p_inc.refused_files,
                            p_cold.tally_refused_files,
                            p_cold.tally_refused,
                            p_cold.refused_files
                        )));
                    }
                    if p_inc.rules_loaded != p_cold.rules_loaded {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc: rules_loaded={} expected {}",
                            p_inc.rules_loaded, p_cold.rules_loaded
                        )));
                    }
                    if let Some(ref err) = p_inc.refused_error {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: refused_error={err:?}"
                        )));
                    }
                    if p_inc.unread != 0 {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: unread={} (expected 0)",
                            p_inc.unread
                        )));
                    }
                    if p_inc.unknowns > cfg.max_unknowns {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: unknowns={} (expected <= {})",
                            p_inc.unknowns, cfg.max_unknowns
                        )));
                    }
                    if !warm_cache_reused {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} inc {incremental_scope}: .ryocache outcome cache was not reused (loaded={warm_cache_loaded}, created={warm_cache_created}, before={caches_before:?}, after={caches_after:?})"
                        )));
                    }

                    let is_cross_file = cfg.mode == "tastemaker";
                    let (pass_label, inc_parity_str, inc_wall_budget, inc_rss_budget, det_label) =
                        if incremental_scope == "file" {
                            if p_inc.tally_files < 1 {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc 1f: tally_files={} (expected >= 1)",
                                    p_inc.tally_files
                                )));
                            }
                            if !is_cross_file
                                && (p_inc.files_selected != 1
                                    || p_inc.tally_files != 1
                                    || warm_cache_loaded != 1)
                            {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc 1f: files_selected={} tally_files={} warm_cache_loaded={} (expected 1 of {})",
                                    p_inc.files_selected,
                                    p_inc.tally_files,
                                    warm_cache_loaded,
                                    p_inc.files_listed
                                )));
                            } else if is_cross_file
                                && p_inc.files_listed > 1
                                && p_inc.tally_files >= p_inc.files_listed
                            {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc 1f: tally_files={} >= files_listed={}",
                                    p_inc.tally_files, p_inc.files_listed
                                )));
                            }
                            let expected_paths_sha =
                                crate::sha256_sorted_paths([expected_edited.as_str()]);
                            if p_inc.selected_paths_sha256 != expected_paths_sha {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc 1f: selected_paths_sha256 mismatch for pinned {expected_edited:?}: got {} expected {}",
                                    &p_inc.selected_paths_sha256
                                        [..p_inc.selected_paths_sha256.len().min(16)],
                                    &expected_paths_sha[..expected_paths_sha.len().min(16)],
                                )));
                            }
                            if p_inc.live_paths_sha256 != expected_paths_sha
                                || p_inc.replayed_paths_sha256 != empty_paths_sha256
                            {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc 1f: live/replayed path inventory mismatch for pinned {expected_edited:?}: live={} replayed={} expected_live={}",
                                    &p_inc.live_paths_sha256[..p_inc.live_paths_sha256.len().min(16)],
                                    &p_inc.replayed_paths_sha256
                                        [..p_inc.replayed_paths_sha256.len().min(16)],
                                    &expected_paths_sha[..expected_paths_sha.len().min(16)],
                                )));
                            }
                            if p_cold.tally_evaluated > 1
                                && p_inc.tally_evaluated >= p_cold.tally_evaluated
                            {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc 1f: tally_evaluated={} >= cold {}",
                                    p_inc.tally_evaluated, p_cold.tally_evaluated
                                )));
                            } else if p_cold.tally_evaluated == 1 && p_inc.tally_evaluated > 1 {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc 1f: tally_evaluated={} > 1",
                                    p_inc.tally_evaluated
                                )));
                            }
                            let cold_dump_res = read_bounded_string(&dump_10w);
                            let inc_dump_res = read_bounded_string(&dump_inc);
                            let parity_str = match (cold_dump_res, inc_dump_res) {
                                (Err(err), _) => {
                                    inc_ok = false;
                                    failures.push(format_error(format_args!(
                                        "{name} inc 1f: failed to read cold dump {}: {err}",
                                        dump_10w.display()
                                    )));
                                    String::from("dump-err")
                                }
                                (_, Err(err)) => {
                                    inc_ok = false;
                                    failures.push(format_error(format_args!(
                                        "{name} inc 1f: failed to read incremental dump {}: {err}",
                                        dump_inc.display()
                                    )));
                                    String::from("dump-err")
                                }
                                (Ok(cold_text), Ok(inc_text)) => {
                                    let mut expected_lines: Vec<&str> = Vec::with_capacity(64);
                                    let mut dump_parse_err: Option<String> = None;
                                    let mut err_buf = String::with_capacity(128);
                                    for (idx, line) in cold_text.lines().enumerate() {
                                        if line.trim().is_empty() {
                                            continue;
                                        }
                                        match serde_json::from_str::<serde_json::Value>(line) {
                                            Ok(v) => {
                                                match v
                                                    .get("file")
                                                    .and_then(serde_json::Value::as_str)
                                                {
                                                    Some(file) => {
                                                        if expected_edited == file {
                                                            expected_lines.push(line);
                                                        }
                                                    }
                                                    None => {
                                                        err_buf.clear();
                                                        write!(
                                                            &mut err_buf,
                                                            "{name} inc 1f: cold dump {} line {} missing \"file\" string",
                                                            dump_10w.display(),
                                                            idx + 1
                                                        ).unwrap_or(());
                                                        dump_parse_err =
                                                            Some(std::mem::take(&mut err_buf));
                                                        break;
                                                    }
                                                }
                                            }
                                            Err(err) => {
                                                err_buf.clear();
                                                write!(
                                                    &mut err_buf,
                                                    "{name} inc 1f: malformed JSON in cold dump {} line {}: {err}",
                                                    dump_10w.display(),
                                                    idx + 1
                                                ).unwrap_or(());
                                                dump_parse_err = Some(std::mem::take(&mut err_buf));
                                                break;
                                            }
                                        }
                                    }
                                    if let Some(err) = dump_parse_err {
                                        inc_ok = false;
                                        failures.push(err);
                                        String::from("dump-err")
                                    } else {
                                        let inc_lines: Vec<&str> = inc_text
                                            .lines()
                                            .filter(|l| !l.trim().is_empty())
                                            .collect();
                                        let cmp_inc = compare_finding_slices(
                                            &inc_lines,
                                            &expected_lines,
                                            cfg.dedup_compare,
                                        );
                                        if !cmp_inc.exact_match {
                                            inc_ok = false;
                                            failures.push(format_error(format_args!(
                                                "{name} inc 1f finding parity mismatch: actual={} expected={} missing={} extra={}",
                                                cmp_inc.actual_count,
                                                cmp_inc.oracle_count,
                                                cmp_inc.missing,
                                                cmp_inc.extra
                                            )));
                                        }
                                        format_error(format_args!(
                                            "{}/{}",
                                            cmp_inc.actual_count, cmp_inc.oracle_count
                                        ))
                                    }
                                }
                            };
                            let wb = cfg.max_inc_1f_wall_s.unwrap_or_else(|| {
                                cold_wall_budget.min((warm_wall_budget * 3.0).max(2.50))
                            });
                            let rb = cfg.max_inc_1f_rss_mb.unwrap_or_else(|| {
                                cold_rss_budget.min((warm_rss_budget * 3.0).max(300.0))
                            });
                            let det = if inc_ok && warm_cache_reused {
                                if p_inc.tally_files == 1 {
                                    "1f+cache"
                                } else {
                                    "inc+cache"
                                }
                            } else {
                                "FAIL"
                            };
                            ("inc 1f", parity_str, wb, rb, det)
                        } else {
                            if p_inc.files_selected != expected_files_count {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc full: files_selected={} != expected={expected_files_count}",
                                    p_inc.files_selected
                                )));
                            }
                            if p_inc.selected_paths_sha256 != expected_selected_paths_sha256
                                || p_inc.selected_paths_sha256 != p_cold.selected_paths_sha256
                            {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc full: selected_paths_sha256 mismatch: inc={} cold={} expected={}",
                                    &p_inc.selected_paths_sha256
                                        [..p_inc.selected_paths_sha256.len().min(16)],
                                    &p_cold.selected_paths_sha256
                                        [..p_cold.selected_paths_sha256.len().min(16)],
                                    &expected_selected_paths_sha256
                                        [..expected_selected_paths_sha256.len().min(16)],
                                )));
                            }
                            if p_inc.tally_files < 1 {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc full: tally_files={} (expected >= 1)",
                                    p_inc.tally_files
                                )));
                            }
                            if !is_cross_file && p_inc.tally_files != 1 {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc full: tally_files={} (expected 1 edited file re-evaluated)",
                                    p_inc.tally_files
                                )));
                            }
                            if !is_cross_file {
                                let expected_live_sha =
                                    crate::sha256_sorted_paths([expected_edited.as_str()]);
                                let expected_replayed_sha = crate::sha256_sorted_paths(
                                    expected_files
                                        .iter()
                                        .map(String::as_str)
                                        .filter(|p| *p != expected_edited.as_str()),
                                );
                                if p_inc.live_paths_sha256 != expected_live_sha {
                                    inc_ok = false;
                                    failures.push(format_error(format_args!(
                                        "{name} inc full: live_paths_sha256 mismatch for edited {expected_edited:?}: got {} expected {}",
                                        &p_inc.live_paths_sha256
                                            [..p_inc.live_paths_sha256.len().min(16)],
                                        &expected_live_sha[..expected_live_sha.len().min(16)],
                                    )));
                                }
                                if p_inc.replayed_paths_sha256 != expected_replayed_sha {
                                    inc_ok = false;
                                    failures.push(format_error(format_args!(
                                        "{name} inc full: replayed_paths_sha256 mismatch for unchanged files: got {} expected {}",
                                        &p_inc.replayed_paths_sha256
                                            [..p_inc.replayed_paths_sha256.len().min(16)],
                                        &expected_replayed_sha
                                            [..expected_replayed_sha.len().min(16)],
                                    )));
                                }
                            }
                            if !is_cross_file
                                && p_inc.files_selected >= 2
                                && p_inc.cache_replayed != p_inc.files_selected - 1
                            {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc full: cache_replayed={} != expected unchanged files {} (files_selected={})",
                                    p_inc.cache_replayed,
                                    p_inc.files_selected - 1,
                                    p_inc.files_selected,
                                )));
                            }
                            let cold_sha256_all = rows[0].sha256_all.as_deref().unwrap_or("");
                            let full_ok = p_inc.rows_emitted == p_cold.rows_emitted
                                && p_inc.sha256_all == cold_sha256_all
                                && p_inc.sha256_dedup == p_cold.sha256_dedup;
                            if !full_ok {
                                inc_ok = false;
                                failures.push(format_error(format_args!(
                                    "{name} inc full parity mismatch: inc=({}, {}) vs cold=({}, {})",
                                    p_inc.rows_emitted,
                                    &p_inc.sha256_all[..p_inc.sha256_all.len().min(16)],
                                    p_cold.rows_emitted,
                                    &cold_sha256_all[..cold_sha256_all.len().min(16)]
                                )));
                            }
                            let cold_dump_res = read_bounded_string(&dump_10w);
                            let inc_dump_res = read_bounded_string(&dump_inc);
                            let parity_str = match (cold_dump_res, inc_dump_res) {
                                (Err(err), _) => {
                                    inc_ok = false;
                                    failures.push(format_error(format_args!(
                                        "{name} inc full: failed to read cold dump {}: {err}",
                                        dump_10w.display()
                                    )));
                                    String::from("dump-err")
                                }
                                (_, Err(err)) => {
                                    inc_ok = false;
                                    failures.push(format_error(format_args!(
                                        "{name} inc full: failed to read incremental dump {}: {err}",
                                        dump_inc.display()
                                    )));
                                    String::from("dump-err")
                                }
                                (Ok(cold_text), Ok(inc_text)) => {
                                    let cold_dump_sha = sha256_bytes_hex(cold_text.as_bytes());
                                    let inc_dump_sha = sha256_bytes_hex(inc_text.as_bytes());
                                    if cold_dump_sha != cold_sha256_all {
                                        inc_ok = false;
                                        failures.push(format_error(format_args!(
                                            "{name} inc full: cold dump SHA-256 mismatch: dump={cold_dump_sha} summary={cold_sha256_all}"
                                        )));
                                    }
                                    if inc_dump_sha != p_inc.sha256_all {
                                        inc_ok = false;
                                        failures.push(format_error(format_args!(
                                            "{name} inc full: incremental dump SHA-256 mismatch: dump={inc_dump_sha} summary={}",
                                            p_inc.sha256_all
                                        )));
                                    }
                                    let label = format_error(format_args!("{name} inc full"));
                                    match (
                                        parse_canonical_dump_lines(&dump_10w, &cold_text, &label),
                                        parse_canonical_dump_lines(&dump_inc, &inc_text, &label),
                                    ) {
                                        (Err(err), _) | (_, Err(err)) => {
                                            inc_ok = false;
                                            failures.push(err);
                                            String::from("dump-err")
                                        }
                                        (Ok(cold_lines), Ok(inc_lines)) => {
                                            if cold_lines.len() != p_cold.rows_emitted
                                                || inc_lines.len() != p_inc.rows_emitted
                                            {
                                                inc_ok = false;
                                                failures.push(format_error(format_args!(
                                                    "{name} inc full: dump row count mismatch: inc_dump={} (summary={}) cold_dump={} (summary={})",
                                                    inc_lines.len(),
                                                    p_inc.rows_emitted,
                                                    cold_lines.len(),
                                                    p_cold.rows_emitted,
                                                )));
                                            }
                                            if inc_lines != cold_lines {
                                                inc_ok = false;
                                                let first_diff = inc_lines
                                                    .iter()
                                                    .zip(cold_lines.iter())
                                                    .position(|(a, b)| a != b)
                                                    .unwrap_or_else(|| {
                                                        inc_lines.len().min(cold_lines.len())
                                                    });
                                                let cmp_full = compare_finding_slices(
                                                    &inc_lines,
                                                    &cold_lines,
                                                    false,
                                                );
                                                failures.push(format_error(format_args!(
                                                    "{name} inc full canonical dump line-for-line mismatch at line {first_diff}: actual={} expected={} missing={} extra={}",
                                                    inc_lines.len(),
                                                    cold_lines.len(),
                                                    cmp_full.missing,
                                                    cmp_full.extra,
                                                )));
                                            }
                                            format_error(format_args!(
                                                "{}/{}",
                                                inc_lines.len(),
                                                cold_lines.len()
                                            ))
                                        }
                                    }
                                }
                            };
                            let wb = cfg.max_inc_full_wall_s.unwrap_or(cold_wall_budget);
                            let rb = cfg.max_inc_full_rss_mb.unwrap_or(cold_rss_budget);
                            let det = if inc_ok && warm_cache_reused {
                                "full+cache"
                            } else {
                                "FAIL"
                            };
                            ("inc full", parity_str, wb, rb, det)
                        };

                    if inc_rss_mb <= 0.0 {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} {pass_label}: unavailable peak_rss_mb telemetry ({inc_rss_mb:.1} MB)"
                        )));
                    }
                    if inc_wall_s > inc_wall_budget {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} {pass_label} wall {inc_wall_s:.3}s > budget {inc_wall_budget:.3}s"
                        )));
                    }
                    if inc_rss_mb > inc_rss_budget {
                        inc_ok = false;
                        failures.push(format_error(format_args!(
                            "{name} {pass_label} RSS {inc_rss_mb:.1} MB > budget {inc_rss_budget:.1} MB"
                        )));
                    }

                    rows.push(GateRow {
                        target: name.to_owned(),
                        pass: pass_label.to_owned(),
                        files: p_inc.tally_files,
                        rules: p_inc.rules_loaded,
                        parity: inc_parity_str,
                        wall_s: inc_wall_s,
                        wall_budget_s: inc_wall_budget,
                        cpu_s: inc_cpu_s,
                        process_wall_s: p_inc.proc_wall_s.max(r_inc.proc_wall_s),
                        process_cpu_s: p_inc.proc_cpu_s,
                        rss_mb: inc_rss_mb,
                        rss_budget_mb: inc_rss_budget,
                        det: String::from(if inc_ok { det_label } else { "FAIL" }),
                        effective_workers: Some(p_inc.effective_workers),
                        sha256_all: Some(p_inc.sha256_all),
                        sha256_unsorted: p_inc.sha256_unsorted,
                        unknowns: Some(p_inc.unknowns),
                        unread: Some(p_inc.unread),
                        ok: inc_ok,
                        oracle: None,
                        inc_meta: Some(IncrementalMeta {
                            edited_file: p_inc.edited_file,
                            tally_files: p_inc.tally_files,
                            files_listed: p_inc.files_listed,
                            tally_reads: p_inc.tally_reads,
                            tally_evaluated: p_inc.tally_evaluated,
                            cold_evaluated: p_cold.tally_evaluated,
                            cache_replayed: p_inc.cache_replayed,
                            warm_cache_files: caches_before.len(),
                            warm_cache_loaded,
                            warm_cache_created,
                            warm_cache_reused,
                        }),
                        refused_files: Some(p_inc.tally_refused_files),
                        refused: Some(p_inc.tally_refused),
                    });
                } else {
                    let pass_label = if incremental_scope == "file" {
                        "inc 1f"
                    } else {
                        "inc full"
                    };
                    failures.push(format_error(format_args!(
                        "{name} {pass_label}: parent gate could not select an eligible comment-safe file from workload inventory ({expected_files_count} files)"
                    )));
                    rows.push(GateRow {
                        target: name.to_owned(),
                        pass: pass_label.to_owned(),
                        files: 0,
                        rules: p_cold.rules_loaded,
                        parity: String::from("no-eligible-file"),
                        wall_s: 0.0,
                        wall_budget_s: 0.0,
                        cpu_s: 0.0,
                        process_wall_s: 0.0,
                        process_cpu_s: 0.0,
                        rss_mb: 0.0,
                        rss_budget_mb: 0.0,
                        det: String::from("FAIL"),
                        effective_workers: None,
                        sha256_all: None,
                        sha256_unsorted: String::new(),
                        unknowns: None,
                        unread: None,
                        ok: false,
                        oracle: None,
                        inc_meta: None,
                        refused_files: None,
                        refused: None,
                    });
                }
            }

            // 4. Optional cold 1-worker pass verifying 1w == Nw determinism.
            if include_1w && workers > 1 {
                args_buf.truncate(base_len);
                let publication_1w =
                    work_dir.join(format_error(format_args!("{name}_1w.unsorted.jsonl")));
                args_buf.extend([
                    String::from("--workers"),
                    String::from("1"),
                    String::from("--dump-unsorted-jsonl"),
                    publication_1w.display().to_string(),
                ]);
                let r_1w = run_child(binary, &args_buf)?;
                if r_1w.rc != 0 {
                    failures.push(format_error(format_args!(
                        "{name} cold 1w exited {}: {}",
                        r_1w.rc,
                        r_1w.stderr.trim()
                    )));
                    return Ok(());
                }
                let w1_label = format_error(format_args!("{name} cold 1w"));
                let p_1w = parse_summary(&r_1w.stdout, &w1_label)?;
                let w1_wall_s = p_1w.wall_ms / 1000.0;
                let w1_cpu_s = p_1w.cpu_ms / 1000.0;
                let w1_rss_mb = p_1w.peak_rss_mb;
                let w1_wall_budget = cfg.max_cold_1w_wall_s * single_wall_scale;
                let cold_sha256_all = rows[0].sha256_all.as_deref().unwrap_or("");
                let det_1w = p_1w.effective_workers == 1
                    && p_1w.rules_loaded == p_cold.rules_loaded
                    && p_1w.files_listed == expected_files_count
                    && p_1w.files_selected == expected_files_count
                    && p_1w.selected_paths_sha256 == expected_selected_paths_sha256
                    && p_1w.selected_paths_sha256 == p_cold.selected_paths_sha256
                    && p_1w.live_paths_sha256 == expected_selected_paths_sha256
                    && p_1w.replayed_paths_sha256 == empty_paths_sha256
                    && p_1w.rows_emitted == p_cold.rows_emitted
                    && p_1w.sha256_all == cold_sha256_all
                    && p_1w.sha256_dedup == p_cold.sha256_dedup
                    && p_1w.unknowns == p_cold.unknowns
                    && p_1w.unknowns <= cfg.max_unknowns
                    && p_1w.unread == 0
                    && p_1w.tally_files == expected_files_count
                    && p_1w.cache_replayed == 0
                    && p_1w.tally_refused_files == p_cold.tally_refused_files
                    && p_1w.tally_refused == p_cold.tally_refused
                    && p_1w.refused_files == p_cold.refused_files
                    && p_1w.refused_error.is_none();
                if p_1w.effective_workers != 1 {
                    failures.push(format_error(format_args!(
                        "{name} cold 1w: effective_workers={} (expected exact 1)",
                        p_1w.effective_workers
                    )));
                }
                let stream_1w = read_publication(&publication_1w)?;
                let (digest_1w, digest_1w_err) =
                    check_publication_digest(&w1_label, &stream_1w, &p_1w.sha256_unsorted);
                if let Some(err) = digest_1w_err {
                    failures.push(err);
                }
                let order = compare_publications(&stream_1w, &cold_stream);
                let order_ok = order.is_ok() && digest_1w == p_1w.sha256_unsorted;
                let mut w1_ok = order_ok;
                if let Err(err) = order {
                    failures.push(format_error(format_args!("{name} 1w vs {workers}w: {err}")));
                }
                if w1_rss_mb <= 0.0 {
                    w1_ok = false;
                    failures.push(format_error(format_args!(
                        "{name} cold 1w: unavailable peak_rss_mb telemetry ({w1_rss_mb:.1} MB)"
                    )));
                }
                if !det_1w {
                    w1_ok = false;
                    failures.push(format_error(format_args!(
                        "{name} 1w vs {workers}w determinism mismatch: 1w=({}, {}) vs {workers}w=({}, {})",
                        p_1w.rows_emitted,
                        &p_1w.sha256_all[..p_1w.sha256_all.len().min(16)],
                        p_cold.rows_emitted,
                        &cold_sha256_all[..cold_sha256_all.len().min(16)]
                    )));
                }
                if w1_wall_s > w1_wall_budget {
                    w1_ok = false;
                    failures.push(format_error(format_args!(
                        "{name} cold 1w wall {w1_wall_s:.3}s > budget {w1_wall_budget:.3}s"
                    )));
                }
                if w1_rss_mb > cfg.max_cold_1w_rss_mb {
                    w1_ok = false;
                    failures.push(format_error(format_args!(
                        "{name} cold 1w RSS {w1_rss_mb:.1} MB > budget {:.1} MB",
                        cfg.max_cold_1w_rss_mb
                    )));
                }
                rows.push(GateRow {
                    target: name.to_owned(),
                    pass: String::from("cold 1w"),
                    files: p_1w.files_listed,
                    rules: p_1w.rules_loaded,
                    parity: format_error(format_args!("{} rows", p_1w.rows_emitted)),
                    wall_s: w1_wall_s,
                    wall_budget_s: w1_wall_budget,
                    cpu_s: w1_cpu_s,
                    process_wall_s: p_1w.proc_wall_s.max(r_1w.proc_wall_s),
                    process_cpu_s: p_1w.proc_cpu_s,
                    rss_mb: w1_rss_mb,
                    rss_budget_mb: cfg.max_cold_1w_rss_mb,
                    det: if det_1w && order_ok {
                        if cold_workers > 1 {
                            format_error(format_args!("1w=={cold_workers}w"))
                        } else {
                            String::from("1w==1w (clamped)")
                        }
                    } else {
                        String::from("FAIL")
                    },
                    effective_workers: Some(p_1w.effective_workers),
                    sha256_all: Some(p_1w.sha256_all),
                    sha256_unsorted: digest_1w,
                    unknowns: Some(p_1w.unknowns),
                    unread: Some(p_1w.unread),
                    ok: w1_ok,
                    oracle: None,
                    inc_meta: None,
                    refused_files: Some(p_1w.tally_refused_files),
                    refused: Some(p_1w.tally_refused),
                });
            }

            // 5. Oracle parity check.
            let before_parity = failures.len();
            if cfg.native_oxlint_oracle {
                let out_oracle =
                    work_dir.join(format_error(format_args!("{name}-oxlint-oracle.jsonl")));
                args_buf.truncate(base_len);
                args_buf.push(String::from("--print-workload"));
                let inv_run = run_child(binary, &args_buf)?;
                if inv_run.rc != 0 {
                    failures.push(format_error(format_args!(
                        "{name}: workload inventory failed: {}",
                        inv_run.stderr.trim()
                    )));
                    if let Some(first) = rows.first_mut() {
                        first.parity = String::from("no oracle");
                        first.ok = false;
                    }
                    return Ok(());
                }
                let inventory: Vec<WorkloadInventoryItem> = serde_json::from_str(&inv_run.stdout)
                    .map_err(|err| {
                    format_error(format_args!(
                        "{name}: invalid workload inventory JSON: {err}"
                    ))
                })?;
                let err_fixture = cfg
                    .oxlint_input_errors
                    .as_ref()
                    .map(|rel| gate_dir.join(rel));
                if let Err(err) = generate_oxlint_oracle(
                    ts_pack,
                    &repo_path,
                    &out_oracle,
                    &inventory,
                    err_fixture.as_deref(),
                ) {
                    failures.push(format_error(format_args!(
                        "{name}: oxlint oracle failed: {err}"
                    )));
                    if let Some(first) = rows.first_mut() {
                        first.parity = String::from("no oracle");
                        first.ok = false;
                    }
                    return Ok(());
                }
                oracle_path = Some(out_oracle);
            }

            if let Some(mut resolved_oracle) = oracle_path {
                if cfg.mode == "python" {
                    let root = evidence_root.ok_or_else(|| {
                        format_error(format_args!(
                            "{name}: evidence root required for python oracle"
                        ))
                    })?;
                    let req_rel = cfg
                        .request_rel
                        .as_deref()
                        .ok_or_else(|| format_error(format_args!("{name}: missing request_rel")))?;
                    let files_rel = cfg
                        .files_rel
                        .as_deref()
                        .ok_or_else(|| format_error(format_args!("{name}: missing files_rel")))?;
                    let expanded =
                        work_dir.join(format_error(format_args!("{name}-full-oracle.jsonl")));
                    let request_full = root.join(req_rel);
                    let files_full = root.join(files_rel);
                    match extend_ruff_oracle(&RuffOracleInputs {
                        pack: py_pack,
                        request_path: &request_full,
                        root: &repo_path,
                        file_list: &files_full,
                        legacy_path: &resolved_oracle,
                        output: &expanded,
                        dedup: cfg.dedup_compare,
                    }) {
                        Ok(archived_count) => {
                            if let Some(expected_archived) = cfg.archived_findings
                                && archived_count != expected_archived
                            {
                                failures.push(format_error(format_args!(
                                    "{name}: archived oracle count {archived_count} != expected {expected_archived}"
                                )));
                            }
                            resolved_oracle = expanded;
                        }
                        Err(err) => {
                            failures.push(format_error(format_args!(
                                "{name}: full Ruff oracle failed: {err}"
                            )));
                            if let Some(first) = rows.first_mut() {
                                first.parity = String::from("no oracle");
                                first.ok = false;
                            }
                            return Ok(());
                        }
                    }
                }
                let cmp_res = compare_oracle(&dump_10w, &resolved_oracle, cfg.dedup_compare)?;
                let parity_str = format_error(format_args!(
                    "{}/{}",
                    cmp_res.actual_count, cmp_res.oracle_count
                ));
                if let Some(expected_findings) = cfg.expected_findings
                    && cmp_res.oracle_count != expected_findings
                {
                    failures.push(format_error(format_args!(
                        "{name}: pinned oracle count {} != expected {expected_findings}",
                        cmp_res.oracle_count
                    )));
                }
                if cfg.require_exact_oracle {
                    if !cmp_res.exact_match {
                        failures.push(format_error(format_args!(
                            "{name}: oracle mismatch actual={} oracle={} missing={} ({:?}) extra={} ({:?})",
                            cmp_res.actual_count,
                            cmp_res.oracle_count,
                            cmp_res.missing,
                            cmp_res.missing_top,
                            cmp_res.extra,
                            cmp_res.extra_top
                        )));
                    }
                } else if cmp_res.missing > cfg.max_oracle_missing
                    || cmp_res.extra > cfg.max_oracle_extra
                {
                    failures.push(format_error(format_args!(
                        "{name}: oracle drift missing={} (max {}) extra={} (max {}) missing rules={:?} extra rules={:?}",
                        cmp_res.missing,
                        cfg.max_oracle_missing,
                        cmp_res.extra,
                        cfg.max_oracle_extra,
                        cmp_res.missing_top,
                        cmp_res.extra_top
                    )));
                }
                if let Some(first) = rows.first_mut() {
                    first.parity = parity_str;
                    first.ok = first.ok && failures.len() == before_parity;
                    first.oracle = Some(cmp_res);
                }
            } else if let Some(first) = rows.first_mut() {
                first.parity = format_error(format_args!("{} rows", p_cold.rows_emitted));
                first.ok = first.ok && failures.len() == before_parity;
            }
            Ok(())
        })();
        drop(fs::remove_dir_all(&cache_dir));
        result?;
        Ok((rows, failures))
    }
}

#[cfg(test)]
fn evaluate_target(
    name: &str,
    cfg: &TargetConfig,
    run: &GateRun<'_>,
    run_child: impl FnMut(&Path, &[String]) -> Result<ChildRun, String>,
) -> Result<(Vec<GateRow>, Vec<String>), String> {
    run.evaluate_target(name, cfg, run_child)
}

// ---------------------------------------------------------------------------
// BMF, Markdown, JSON report output & table rendering
// ---------------------------------------------------------------------------

fn round_decimals(value: f64, decimals: i32) -> f64 {
    let factor = 10_f64.powi(decimals);
    (value.max(0.0) * factor).round() / factor
}

/// Encode gate measurements in Asymptote Bencher Metric Format (BMF).
pub fn format_bmf(rows: &[GateRow]) -> serde_json::Value {
    let mut doc = serde_json::Map::new();
    let mut bench_name = String::with_capacity(64);
    for row in rows {
        let pass_slug = row.pass.replace(' ', "-");
        bench_name.clear();
        write!(&mut bench_name, "{}/{pass_slug}", row.target).unwrap_or(());
        doc.insert(
            std::mem::take(&mut bench_name),
            serde_json::json!({
                "cpu_s": { "value": round_decimals(row.cpu_s, 6) },
                "peak_rss_mb": { "value": round_decimals(row.rss_mb, 3) },
                "process_cpu_s": { "value": round_decimals(row.process_cpu_s, 6) },
                "process_wall_s": { "value": round_decimals(row.process_wall_s, 6) },
                "wall_s": { "value": round_decimals(row.wall_s, 6) },
            }),
        );
    }
    serde_json::Value::Object(doc)
}

/// Render a structured Markdown summary report for nightly artifacts and step summaries.
pub fn format_markdown_report(
    mode: &str,
    corpus_source: &str,
    rows: &[GateRow],
    failures: &[String],
    total_wall_s: f64,
) -> String {
    let verdict = if failures.is_empty() { "PASS" } else { "FAIL" };
    let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let passed = rows.iter().filter(|r| r.ok).count();
    let mut out = String::with_capacity(1024);
    writeln!(out, "# Ryo E2E Ecosystem Parity & Perf Report ({verdict})").unwrap_or(());
    writeln!(out).unwrap_or(());
    writeln!(out, "- **Mode**: `{mode}`").unwrap_or(());
    writeln!(out, "- **Corpus source**: `{corpus_source}`").unwrap_or(());
    writeln!(
        out,
        "- **Host**: `{}/{}` (`{cpus}` CPUs)",
        env::consts::OS,
        env::consts::ARCH
    )
    .unwrap_or(());
    writeln!(out, "- **Total gate wall time**: `{total_wall_s:.2}s`").unwrap_or(());
    writeln!(out, "- **Checks**: `{passed}/{}` passed", rows.len()).unwrap_or(());
    writeln!(out).unwrap_or(());
    writeln!(
        out,
        "| Target | Pass | Files | Rules | Parity | Lint wall (s) | Lint CPU (s) | Peak RSS (MB) | Determinism | Status |"
    ).unwrap_or(());
    writeln!(
        out,
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |"
    )
    .unwrap_or(());
    for row in rows {
        let status = if row.ok { "PASS" } else { "FAIL" };
        writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {:.3} / {:.2} | {:.3} | {:.1} / {:.0} | {} | {} |",
            row.target,
            row.pass,
            row.files,
            row.rules,
            row.parity,
            row.wall_s,
            row.wall_budget_s,
            row.cpu_s,
            row.rss_mb,
            row.rss_budget_mb,
            row.det,
            status
        )
        .unwrap_or(());
    }
    let oracle_rows: Vec<&GateRow> = rows.iter().filter(|r| r.oracle.is_some()).collect();
    if !oracle_rows.is_empty() {
        writeln!(out).unwrap_or(());
        writeln!(out, "## Diagnostic Oracle Parity").unwrap_or(());
        writeln!(out).unwrap_or(());
        for row in oracle_rows {
            if let Some(ref ora) = row.oracle {
                writeln!(
                    out,
                    "- **`{}`**: actual=`{}`, oracle=`{}`, exact_match=`{}`, missing=`{}`, extra=`{}`",
                    row.target,
                    ora.actual_count,
                    ora.oracle_count,
                    ora.exact_match,
                    ora.missing,
                    ora.extra
                ).unwrap_or(());
            }
        }
    }
    if !failures.is_empty() {
        writeln!(out).unwrap_or(());
        writeln!(out, "## Failures").unwrap_or(());
        writeln!(out).unwrap_or(());
        for msg in failures {
            writeln!(out, "- {msg}").unwrap_or(());
        }
    }
    out
}

/// Persist structured JSON, Markdown, and BMF reports into `report_dir` (and `$GITHUB_STEP_SUMMARY`).
pub fn write_reports(
    report_dir: &Path,
    mode: &str,
    corpus_source: &str,
    rows: &[GateRow],
    failures: &[String],
    total_wall_s: f64,
) -> Result<(), String> {
    let summary_path = env::var("GITHUB_STEP_SUMMARY")
        .ok()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    write_reports_with_summary(
        report_dir,
        mode,
        corpus_source,
        rows,
        failures,
        total_wall_s,
        summary_path.as_deref(),
    )
}

fn write_reports_with_summary(
    report_dir: &Path,
    mode: &str,
    corpus_source: &str,
    rows: &[GateRow],
    failures: &[String],
    total_wall_s: f64,
    step_summary: Option<&Path>,
) -> Result<(), String> {
    fs::create_dir_all(report_dir).map_err(|err| {
        format_error(format_args!(
            "failed to create {}: {err}",
            report_dir.display()
        ))
    })?;
    let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let generated_unix_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let payload = serde_json::json!({
        "generated_unix_s": generated_unix_s,
        "mode": mode,
        "corpus_source": corpus_source,
        "platform": {
            "os": env::consts::OS,
            "arch": env::consts::ARCH,
            "cpu_count": cpus,
        },
        "total_wall_s": round_decimals(total_wall_s, 3),
        "ok": failures.is_empty(),
        "rows": rows,
        "failures": failures,
    });
    let mut json_text = serde_json::to_string_pretty(&payload)
        .map_err(|err| format_error(format_args!("failed to serialize report.json: {err}")))?;
    json_text.push('\n');
    fs::write(report_dir.join("report.json"), &json_text)
        .map_err(|err| format_error(format_args!("failed to write report.json: {err}")))?;

    let markdown = format_markdown_report(mode, corpus_source, rows, failures, total_wall_s);
    fs::write(report_dir.join("report.md"), &markdown)
        .map_err(|err| format_error(format_args!("failed to write report.md: {err}")))?;

    let mut bmf_text = serde_json::to_string_pretty(&format_bmf(rows))
        .map_err(|err| format_error(format_args!("failed to serialize bmf.json: {err}")))?;
    bmf_text.push('\n');
    fs::write(report_dir.join("bmf.json"), &bmf_text)
        .map_err(|err| format_error(format_args!("failed to write bmf.json: {err}")))?;

    if let Some(summary_path) = step_summary
        && let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(summary_path)
    {
        writeln!(file, "\n{markdown}").unwrap_or(());
    }
    Ok(())
}

fn print_table(rows: &[GateRow], total_wall_s: f64) {
    let mut header = String::with_capacity(140);
    write!(
        &mut header,
        "{:<18} {:<9} {:>6} {:>5} {:>13} {:>16} {:>8} {:>10} {:>8} {:>18} {:>9} {:>6}",
        "Target",
        "Pass",
        "Files",
        "Rules",
        "Parity",
        "Lint wall (s)",
        "Lint CPU",
        "Proc wall",
        "Proc CPU",
        "Peak RSS (MB)",
        "Det",
        "Status"
    )
    .unwrap_or(());
    let sep = "-".repeat(header.len());
    println!("{sep}");
    println!("{header}");
    println!("{sep}");
    let mut wall_col = String::with_capacity(24);
    let mut rss_col = String::with_capacity(24);
    for row in rows {
        wall_col.clear();
        write!(&mut wall_col, "{:.3}/{:.2}", row.wall_s, row.wall_budget_s).unwrap_or(());
        rss_col.clear();
        write!(&mut rss_col, "{:.1}/{:.0}", row.rss_mb, row.rss_budget_mb).unwrap_or(());
        let status = if row.ok { "PASS" } else { "FAIL" };
        println!(
            "{:<18} {:<9} {:>6} {:>5} {:>13} {:>16} {:>8.3} {:>10.3} {:>8.3} {:>18} {:>9} {:>6}",
            row.target,
            row.pass,
            row.files,
            row.rules,
            row.parity,
            wall_col,
            row.cpu_s,
            row.process_wall_s,
            row.process_cpu_s,
            rss_col,
            row.det,
            status
        );
    }
    println!("{sep}");
    println!("Total gate wall time: {total_wall_s:.2}s (units: seconds, MB = 1024 KiB)");
}

fn nightly_effective_workers(rows: &[GateRow], requested: usize) -> usize {
    rows.iter()
        .filter(|row| row.pass.starts_with("cold ") && row.pass != "cold 1w")
        .filter_map(|row| row.effective_workers)
        .min()
        .unwrap_or(requested)
}

fn nightly_determinism(workers: usize) -> String {
    if workers <= 1 {
        String::from("cold 1w==warm 1w")
    } else {
        format_error(format_args!("1w=={workers}w==warm"))
    }
}

/// Entrypoint for `e2e-shootout gate [...]`.
pub fn run_gate(args: Vec<String>) -> Result<(), String> {
    let cli = parse_gate_cli(args)?;
    let repo_root = locate_repo_root()?;
    let gate_dir = repo_root.join("tools/perf/e2e-gate");
    let budgets_path = cli.budgets.unwrap_or_else(|| gate_dir.join("budgets.toml"));
    let budgets_raw = read_bounded_string(&budgets_path)?;
    let config: BudgetsFile = toml::from_str(&budgets_raw)
        .map_err(|err| format_error(format_args!("invalid {}: {err}", budgets_path.display())))?;

    let binary = match cli.binary {
        Some(path) => path,
        None => env::current_exe().map_err(|error| error.to_string())?,
    };
    let py_pack = repo_root
        .join("projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff");
    let rs_pack = repo_root
        .join("projects/ryo/crates/languages/providers/adapters/rust/benchmarks/linters/clippy");
    let ts_pack = repo_root.join(
        "projects/ryo/crates/languages/providers/adapters/typescript/benchmarks/linters/oxlint",
    );
    if !py_pack.is_dir() || !rs_pack.is_dir() || !ts_pack.is_dir() {
        return Err(format_error(format_args!(
            "linter packs missing ({}, {}, {})",
            py_pack.display(),
            rs_pack.display(),
            ts_pack.display()
        )));
    }
    if cli.torture && cli.incremental {
        return Err("--torture cannot be combined with --incremental".into());
    }

    if cli.torture {
        let t_start = Instant::now();
        let work = tempfile::Builder::new()
            .prefix("ryo-e2e-torture-")
            .tempdir()
            .map_err(|error| error.to_string())?;
        let (rows, failures, gen_ms) =
            torture::run_torture_gate(&binary, &py_pack, &rs_pack, &ts_pack, work.path(), 1.0)?;
        let total_wall_s = t_start.elapsed().as_secs_f64();
        drop(work);
        if let Some(ref dir) = cli.report_dir {
            write_reports(
                dir,
                "torture",
                "synthetic-torture",
                &rows,
                &failures,
                total_wall_s,
            )?;
        }
        if !cli.bmf {
            print_table(&rows, total_wall_s);
            let mut refusals = String::with_capacity(rows.len() * 48);
            for (idx, r) in rows.iter().enumerate() {
                if idx > 0 {
                    refusals.push_str(", ");
                }
                write!(&mut refusals, "{}: refused_files=", r.target).unwrap_or(());
                match r.refused_files {
                    Some(v) => write!(&mut refusals, "{v}").unwrap_or(()),
                    None => refusals.push_str("missing"),
                }
                refusals.push_str(" refused=");
                match r.refused {
                    Some(v) => write!(&mut refusals, "{v}").unwrap_or(()),
                    None => refusals.push_str("missing"),
                }
            }
            println!("Torture fixture generation: {gen_ms:.1} ms | Refusals: {refusals}");
        }
        if !failures.is_empty() {
            eprintln!("\nTORTURE GATE FAILED:");
            for msg in &failures {
                eprintln!("  - {msg}");
            }
            return Err(format_error(format_args!(
                "torture gate failed ({} failures)",
                failures.len()
            )));
        }
        if cli.bmf {
            println!(
                "{}",
                serde_json::to_string_pretty(&format_bmf(&rows))
                    .map_err(|error| error.to_string())?
            );
        } else {
            println!(
                "TORTURE GATE PASSED: 0 panics/OOMs/errors/unread/unknowns, 100% SHA-256 deterministic, all wall/RSS ceilings met."
            );
        }
        return Ok(());
    }

    let targets_cache = discover_targets_cache(cli.targets_cache.as_deref());
    let workers = cli.workers.unwrap_or(config.defaults.workers);

    let evidence_root = discover_evidence_root(cli.evidence_root.as_deref(), &repo_root);
    let t_start = Instant::now();
    let work = tempfile::Builder::new()
        .prefix("ryo-e2e-gate-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    let mut all_rows = Vec::with_capacity(16);
    let mut all_failures = Vec::with_capacity(16);
    let mut run = GateRun {
        binary: &binary,
        gate_dir: &gate_dir,
        evidence_root: evidence_root.as_deref(),
        targets_cache: &targets_cache,
        py_pack: &py_pack,
        rs_pack: &rs_pack,
        ts_pack: &ts_pack,
        workers,
        include_1w: cli.nightly || cli.full,
        include_incremental: !cli.nightly && cli.incremental,
        incremental_scope: &cli.incremental_scope,
        work_dir: work.path(),
        multiworker_wall_scale: 1.0,
        single_wall_scale: 1.0,
    };

    if cli.nightly {
        let effective_cpus =
            std::thread::available_parallelism().map_or(workers, std::num::NonZeroUsize::get);
        if effective_cpus < workers {
            run.multiworker_wall_scale = workers as f64 / effective_cpus as f64;
            run.single_wall_scale = 1.5;
        }
        let corpus_source = if let Some(ref ev_root) = evidence_root {
            let selected: &[String] = if cli.targets.is_empty() {
                &config.defaults.full_targets
            } else {
                &cli.targets
            };
            let mut msg_buf = String::with_capacity(128);
            for name in selected {
                let Some(cfg) = config.targets.get(name) else {
                    msg_buf.clear();
                    write!(&mut msg_buf, "unknown target {name:?}").unwrap_or(());
                    all_failures.push(std::mem::take(&mut msg_buf));
                    continue;
                };
                match run.evaluate_target(name, cfg, run_child) {
                    Ok((rows, failures)) => {
                        all_rows.extend(rows);
                        all_failures.extend(failures);
                    }
                    Err(err) => {
                        msg_buf.clear();
                        write!(&mut msg_buf, "{name}: {err}").unwrap_or(());
                        all_failures.push(std::mem::take(&mut msg_buf));
                    }
                }
            }
            format_error(format_args!("evidence:{}", ev_root.display()))
        } else {
            match torture::run_torture_gate(
                &binary,
                &py_pack,
                &rs_pack,
                &ts_pack,
                &work.path().join("torture"),
                run.single_wall_scale,
            ) {
                Ok((t_rows, t_failures, _)) => {
                    all_rows.extend(t_rows);
                    all_failures.extend(t_failures);
                }
                Err(err) => all_failures.push(format_error(format_args!("torture: {err}"))),
            }

            let public_repos: BTreeMap<&str, (&str, &str)> = PUBLIC_NIGHTLY_REPOS
                .iter()
                .map(|&(repo_name, url, rev)| (repo_name, (url, rev)))
                .collect();
            let selected: Vec<&str> = if cli.targets.is_empty() {
                PUBLIC_NIGHTLY_REPOS
                    .iter()
                    .map(|(name, _, _)| *name)
                    .collect()
            } else {
                cli.targets.iter().map(String::as_str).collect()
            };
            let mut msg_buf = String::with_capacity(128);
            for name in selected {
                let Some(&(url, rev)) = public_repos.get(name) else {
                    msg_buf.clear();
                    write!(&mut msg_buf, "unsupported hosted nightly target {name:?}")
                        .unwrap_or(());
                    all_failures.push(std::mem::take(&mut msg_buf));
                    continue;
                };
                let Some(mut cfg) = config.targets.get(name).cloned() else {
                    msg_buf.clear();
                    write!(&mut msg_buf, "unknown target {name:?}").unwrap_or(());
                    all_failures.push(std::mem::take(&mut msg_buf));
                    continue;
                };
                let repo_dir = match run.ensure_public_repo(name, url, rev) {
                    Ok(dir) => dir,
                    Err(err) => {
                        msg_buf.clear();
                        write!(&mut msg_buf, "{name}: checkout failed: {err}").unwrap_or(());
                        all_failures.push(std::mem::take(&mut msg_buf));
                        continue;
                    }
                };
                cfg.repo_path_override = Some(repo_dir);
                match run.evaluate_target(name, &cfg, run_child) {
                    Ok((rows, failures)) => {
                        all_rows.extend(rows);
                        all_failures.extend(failures);
                    }
                    Err(err) => {
                        msg_buf.clear();
                        write!(&mut msg_buf, "{name}: {err}").unwrap_or(());
                        all_failures.push(std::mem::take(&mut msg_buf));
                    }
                }
            }
            String::from("hosted-public-ecosystem+torture")
        };
        drop(work);

        let total_wall_s = t_start.elapsed().as_secs_f64();
        if let Some(ref dir) = cli.report_dir {
            write_reports(
                dir,
                "nightly",
                &corpus_source,
                &all_rows,
                &all_failures,
                total_wall_s,
            )?;
        }
        if !cli.bmf {
            print_table(&all_rows, total_wall_s);
        }
        if !all_failures.is_empty() {
            eprintln!("\nNIGHTLY E2E GATE FAILED:");
            for msg in &all_failures {
                eprintln!("  - {msg}");
            }
            return Err(format_error(format_args!(
                "nightly e2e gate failed ({} failures)",
                all_failures.len()
            )));
        }
        if cli.bmf {
            println!(
                "{}",
                serde_json::to_string_pretty(&format_bmf(&all_rows))
                    .map_err(|error| error.to_string())?
            );
        } else {
            println!(
                "NIGHTLY E2E GATE PASSED ({corpus_source}): 100% parity, 0 errors/unread, 100% {} SHA-256 determinism, all wall/RSS budgets met.",
                nightly_determinism(nightly_effective_workers(&all_rows, workers))
            );
        }
        return Ok(());
    }

    let evidence_root = evidence_root.as_deref().ok_or(
        "evidence corpus root not found; pass --evidence-root <path> or set RYO_EVIDENCE_ROOT",
    )?;
    let selected: Vec<&str> = if !cli.targets.is_empty() {
        cli.targets.iter().map(String::as_str).collect()
    } else if cli.full {
        config
            .defaults
            .full_targets
            .iter()
            .map(String::as_str)
            .collect()
    } else if cli.fast {
        config
            .defaults
            .fast_targets
            .iter()
            .map(String::as_str)
            .collect()
    } else if cli.incremental {
        match config.defaults.incremental_targets.as_ref() {
            Some(targets) => targets.iter().map(String::as_str).collect(),
            None => DEFAULT_INCREMENTAL_TARGETS.to_vec(),
        }
    } else {
        config
            .defaults
            .fast_targets
            .iter()
            .map(String::as_str)
            .collect()
    };

    let mut msg_buf = String::with_capacity(128);
    for name in selected {
        let Some(cfg) = config.targets.get(name) else {
            msg_buf.clear();
            write!(&mut msg_buf, "unknown target {name:?}").unwrap_or(());
            all_failures.push(std::mem::take(&mut msg_buf));
            continue;
        };
        match run.evaluate_target(name, cfg, run_child) {
            Ok((rows, failures)) => {
                all_rows.extend(rows);
                all_failures.extend(failures);
            }
            Err(err) => {
                msg_buf.clear();
                write!(&mut msg_buf, "{name}: {err}").unwrap_or(());
                all_failures.push(std::mem::take(&mut msg_buf));
            }
        }
    }
    drop(work);
    let total_wall_s = t_start.elapsed().as_secs_f64();
    if let Some(ref dir) = cli.report_dir {
        let mode_name = if cli.full {
            "full"
        } else if cli.incremental {
            "incremental"
        } else {
            "fast"
        };
        let corpus_label = format_error(format_args!("evidence:{}", evidence_root.display()));
        write_reports(
            dir,
            mode_name,
            &corpus_label,
            &all_rows,
            &all_failures,
            total_wall_s,
        )?;
    }
    if !cli.bmf {
        print_table(&all_rows, total_wall_s);
        for row in &all_rows {
            if let Some(ref meta) = row.inc_meta {
                println!(
                    "  {:<18} file={} scanned={}/{} replayed={} reads={} eval={}/{} ryocache={} parity={}",
                    row.target,
                    meta.edited_file.as_deref().unwrap_or("none"),
                    meta.tally_files,
                    meta.files_listed,
                    meta.cache_replayed,
                    meta.tally_reads,
                    meta.tally_evaluated,
                    meta.cold_evaluated,
                    if meta.warm_cache_reused {
                        "REUSED"
                    } else {
                        "MISS"
                    },
                    row.parity
                );
            }
        }
    }
    if !all_failures.is_empty() {
        eprintln!("\nGATE FAILED:");
        for msg in &all_failures {
            eprintln!("  - {msg}");
        }
        return Err(format_error(format_args!(
            "e2e gate failed ({} failures)",
            all_failures.len()
        )));
    }
    if cli.bmf {
        println!(
            "{}",
            serde_json::to_string_pretty(&format_bmf(&all_rows))
                .map_err(|error| error.to_string())?
        );
    } else if cli.incremental {
        println!(
            "GATE PASSED: 100% parity, bounded unknowns, 0 errors/unread, 100% warm-cache determinism, 100% 1-file incremental parity & .ryocache outcome-cache persistence/replay, all wall/RSS budgets met."
        );
    } else {
        println!(
            "GATE PASSED: 100% parity, bounded unknowns, 0 errors/unread, 100% warm-cache determinism, all wall/RSS budgets met."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archived_selection_and_observers_cannot_shrink_workload() {
        let repo_root = locate_repo_root().expect("repo root");
        let pack = repo_root.join(
            "projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff",
        );
        let tmp = tempfile::tempdir().expect("tempdir");
        let archive = tmp.path().join("original.json");
        let original = serde_json::json!({
            "parser_configuration": "python-target=3.10",
            "rule_context": { "tables": {} },
            "selected_rules": ["RUF100"],
            "rule_observations": { "RUF100": [] },
            "query_modules": {},
            "rule_applicability": {},
        });
        fs::write(&archive, serde_json::to_string(&original).expect("json")).expect("write");
        let work = tmp.path().join("work");
        fs::create_dir_all(&work).expect("work");

        let cfg = TargetConfig {
            mode: String::from("python"),
            repo_rel: Some(String::from(".")),
            cache_repo_rel: None,
            repo_path_override: None,
            subdir: None,
            files_rel: None,
            request_rel: Some(String::from("original.json")),
            oracle_rel: None,
            unsorted_oracle_rel: None,
            sha256_unsorted: None,
            tastemaker_pack_rel: None,
            subset: None,
            use_python_pack: true,
            use_rust_pack: false,
            use_typescript_pack: false,
            native_oxlint_oracle: false,
            oxlint_input_errors: None,
            expected_rules: None,
            archived_findings: None,
            expected_findings: None,
            require_exact_oracle: true,
            max_oracle_missing: 0,
            max_oracle_extra: 0,
            dedup_compare: false,
            max_unknowns: 0,
            max_refused_files: 0,
            max_cold_10w_wall_s: 1.0,
            max_cold_10w_rss_mb: 100.0,
            max_warm_10w_wall_s: 1.0,
            max_warm_10w_rss_mb: 100.0,
            max_cold_1w_wall_s: 1.0,
            max_cold_1w_rss_mb: 100.0,
            max_inc_1f_wall_s: None,
            max_inc_1f_rss_mb: None,
            max_inc_full_wall_s: None,
            max_inc_full_rss_mb: None,
        };
        let (args, _) = build_base_args(
            &cfg,
            Some(tmp.path()),
            tmp.path(),
            &pack,
            &pack,
            &pack,
            &work,
        )
        .expect("build_base_args");
        let req_pos = args
            .iter()
            .position(|a| a == "--request-json")
            .expect("--request-json");
        let effective: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&args[req_pos + 1]).expect("read"))
                .expect("json");
        let manifest: toml::Table =
            toml::from_str(&fs::read_to_string(pack.join("benchmark.toml")).expect("toml"))
                .expect("parse");
        let expected_app =
            serde_json::to_value(manifest.get("rule-applicability").expect("app")).expect("value");
        assert_eq!(
            effective,
            serde_json::json!({
                "parser_configuration": "python-target=3.10",
                "rule_context": { "tables": {} },
                "rule_applicability": expected_app,
            })
        );
        assert!(args.iter().any(|a| a == "--include-ruf100"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&archive).expect("orig"))
                .expect("json"),
            original
        );

        let mut all_rules = BTreeSet::new();
        for key in ["defaults", "supporting-rules"] {
            for item in manifest[key].as_array().expect("arr") {
                all_rules.insert(item.as_str().expect("str").to_owned());
            }
        }
        let mut discovered = BTreeSet::new();
        for entry in fs::read_dir(pack.join("rules")).expect("rules") {
            let path = entry.expect("entry").path();
            if path.join("query.star").is_file() {
                discovered.insert(
                    path.file_name()
                        .expect("name")
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        assert_eq!(all_rules, discovered);

        let budgets: BudgetsFile = toml::from_str(
            &fs::read_to_string(repo_root.join("tools/perf/e2e-gate/budgets.toml"))
                .expect("budgets"),
        )
        .expect("parse budgets");
        for target in budgets.targets.values() {
            if target.mode == "python" {
                assert_eq!(target.expected_rules, Some(all_rules.len()));
            }
        }
    }

    #[test]
    fn native_ruff_delta_preserves_adjudication_and_updates_dependent_rule() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let pack = tmp.path().join("pack");
        for rule in ["RUF100", "E501"] {
            let q = pack.join("rules").join(rule).join("query.star");
            fs::create_dir_all(q.parent().expect("parent")).expect("mkdir");
            fs::write(&q, "").expect("touch");
        }
        let binary = tmp.path().join("ruff");
        fs::write(&binary, b"fixture").expect("write");
        let sha = sha256_file_hex(&binary).expect("sha");
        fs::write(
            pack.join("benchmark.toml"),
            format!(
                "version = \"0.16.5\"\nsha256 = [\"{sha}\"]\ndefaults = [\"RUF100\"]\nsupporting-rules = [\"E501\"]\n"
            ),
        )
        .expect("manifest");
        let request = tmp.path().join("request.json");
        fs::write(
            &request,
            r#"{"parser_configuration":"python-target=3.10","selected_rules":["RUF100"]}"#,
        )
        .expect("req");
        let archive = tmp.path().join("archive");
        fs::write(&archive, "old-RUF100\nadjudicated\n").expect("archive");
        let result = tmp.path().join("result");

        let files_path = tmp.path().join("files");
        let inputs = RuffOracleInputs {
            pack: &pack,
            request_path: &request,
            root: tmp.path(),
            file_list: &files_path,
            legacy_path: &archive,
            output: &result,
            dedup: false,
        };
        let count =
            extend_ruff_oracle_with(&inputs, &binary, |_bin, _root, _files, rules, target| {
                assert_eq!(target, "py310");
                let mut map = BTreeMap::new();
                if rules.contains("E501") {
                    map.insert(String::from("new-E501"), 2);
                    map.insert(String::from("unchanged"), 1);
                } else {
                    map.insert(String::from("old-RUF100"), 1);
                    map.insert(String::from("unchanged"), 1);
                }
                Ok(map)
            })
            .expect("extend");
        assert_eq!(count, 2);
        let lines: Vec<String> = fs::read_to_string(&result)
            .expect("read")
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        assert_eq!(lines, vec!["adjudicated", "new-E501", "new-E501"]);

        fs::remove_file(pack.join("rules/E501/query.star")).expect("unlink");
        let err =
            extend_ruff_oracle_with(&inputs, &binary, |_bin, _root, _files, _rules, _target| {
                Ok(BTreeMap::new())
            })
            .expect_err("missing query");
        assert!(err.contains("E501"), "{err}");
    }

    #[test]
    fn oxlint_first_label_is_anchor_even_when_context_comes_earlier() {
        let row = serde_json::json!({
            "filename": "src/main.ts",
            "code": "typescript(no-non-null-asserted-optional-chain)",
            "labels": [
                { "span": { "offset": 17, "length": 1 } },
                { "span": { "offset": 10, "length": 2 } }
            ]
        });
        let files = BTreeSet::from([String::from("src/main.ts")]);
        let rules = BTreeSet::from([String::from(
            "typescript.no-non-null-asserted-optional-chain",
        )]);
        assert_eq!(
            parse_oxlint_finding(&row, &files, &rules).expect("finding"),
            OracleFinding {
                rule: String::from("typescript.no-non-null-asserted-optional-chain"),
                file: String::from("src/main.ts"),
                start: 17,
                end: 18,
            }
        );
    }

    #[test]
    fn oxlint_diagnostic_must_belong_to_selected_workload() {
        let row = serde_json::json!({
            "filename": "a.ts",
            "code": "eslint(example)",
            "labels": [{ "span": { "offset": 0, "length": 1 } }]
        });
        for (files, rules) in [
            (
                BTreeSet::from([String::from("other.ts")]),
                BTreeSet::from([String::from("eslint.example")]),
            ),
            (
                BTreeSet::from([String::from("a.ts")]),
                BTreeSet::from([String::from("eslint.other")]),
            ),
        ] {
            let err = parse_oxlint_finding(&row, &files, &rules).expect_err("outside");
            assert!(err.contains("outside the workload"), "{err}");
        }
    }

    #[test]
    fn ruff_byte_offset_handles_utf8_crlf_cr_and_bom() {
        let data = b"\xef\xbb\xbf\xc3\xa9 = 1\r\nx = 2\ry = 3";
        let starts = compute_line_starts(data);
        assert_eq!(starts, vec![3, 11, 17]);
        assert_eq!(ruff_byte_offset(data, &starts, 1, 1).expect("r1c1"), 3);
        assert_eq!(ruff_byte_offset(data, &starts, 1, 2).expect("r1c2"), 5);
        assert_eq!(ruff_byte_offset(data, &starts, 2, 1).expect("r2c1"), 11);
        assert_eq!(ruff_byte_offset(data, &starts, 3, 1).expect("r3c1"), 17);
    }

    #[test]
    fn vm_hwm_parser_extracts_peak_rss_mb() {
        let status = "Name:\te2e-shootout\nVmPeak:\t204800 kB\nVmHWM:\t  65536 kB\n";
        assert_eq!(parse_vm_hwm_mb(status), Some(64.0));
        assert_eq!(parse_vm_hwm_mb("Name:\tx\n"), None);
    }

    #[test]
    fn write_reports_emits_report_json_markdown_and_bmf() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let rows = vec![GateRow {
            target: String::from("typescript"),
            pass: String::from("cold 10w"),
            files: 709,
            rules: 96,
            parity: String::from("164/164"),
            wall_s: 5.1,
            wall_budget_s: 9.0,
            cpu_s: 20.4,
            process_wall_s: 5.3,
            process_cpu_s: 20.6,
            rss_mb: 3800.0,
            rss_budget_mb: 5050.0,
            det: String::from("base"),
            effective_workers: Some(10),
            sha256_all: Some(String::from("deadbeef")),
            sha256_unsorted: String::from("abcd"),
            unknowns: Some(0),
            unread: Some(0),
            ok: true,
            oracle: Some(OracleComparison {
                oracle_count: 164,
                actual_count: 164,
                exact_match: true,
                missing: 0,
                extra: 0,
                missing_top: Vec::new(),
                extra_top: Vec::new(),
            }),
            inc_meta: None,
            refused_files: None,
            refused: None,
        }];
        let summary_file = tmp.path().join("step_summary.md");
        write_reports_with_summary(
            tmp.path(),
            "nightly",
            "hosted-public-ecosystem+torture",
            &rows,
            &[],
            5.3,
            Some(&summary_file),
        )
        .expect("write_reports");
        assert!(
            fs::read_to_string(&summary_file)
                .expect("step summary")
                .contains("164/164")
        );
        let report_json: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(tmp.path().join("report.json")).expect("report.json"),
        )
        .expect("json");
        assert_eq!(report_json["ok"], serde_json::json!(true));
        assert_eq!(
            report_json["rows"][0]["oracle"]["exact_match"],
            serde_json::json!(true)
        );
        let md = fs::read_to_string(tmp.path().join("report.md")).expect("report.md");
        assert!(md.contains("164/164"));
        assert!(md.contains("Diagnostic Oracle Parity"));
        let bmf: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(tmp.path().join("bmf.json")).expect("bmf.json"),
        )
        .expect("bmf");
        assert_eq!(
            bmf["typescript/cold-10w"]["wall_s"]["value"],
            serde_json::json!(5.1)
        );
    }

    #[test]
    fn torture_fixture_generators_create_expected_files() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let (specs, gen_ms) = torture::generate_all_torture_fixtures(tmp.path()).expect("gen");
        assert!(gen_ms >= 0.0);
        assert_eq!(specs.len(), 4);
        assert!(
            specs["torture-python"]
                .repo_dir
                .join("minified_1mb.py")
                .is_file()
        );
        assert!(
            specs["torture-rust"]
                .repo_dir
                .join("match_200.rs")
                .is_file()
        );
        assert!(
            specs["torture-typescript"]
                .repo_dir
                .join("regex_516.ts")
                .is_file()
        );
        assert!(
            specs["torture-tastemaker"]
                .tastemaker_pack
                .as_ref()
                .expect("pack")
                .is_file()
        );
    }

    #[test]
    fn nightly_summary_only_claims_worker_counts_compared() {
        assert_eq!(nightly_determinism(1), "cold 1w==warm 1w");
        assert_eq!(nightly_determinism(4), "1w==4w==warm");
    }

    #[test]
    fn clamped_worker_pool_does_not_claim_unverified_parallel_determinism() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        let mut budgets: BudgetsFile =
            toml::from_str(&fs::read_to_string("../budgets.toml").unwrap()).unwrap();
        let mut cfg = budgets.targets.remove("polars").unwrap();
        cfg.repo_path_override = Some(dir.to_owned());
        cfg.expected_rules = Some(1);
        cfg.sha256_unsorted = Some(format!("{:x}", Sha256::digest(PUBLICATION)));
        let run = GateRun {
            binary: dir,
            gate_dir: dir,
            evidence_root: Some(dir),
            targets_cache: dir,
            py_pack: dir,
            rs_pack: dir,
            ts_pack: dir,
            workers: 10,
            include_1w: true,
            include_incremental: false,
            incremental_scope: "file",
            work_dir: dir,
            multiworker_wall_scale: 1.0,
            single_wall_scale: 1.0,
        };
        let child = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], PUBLICATION).unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut summary = child_summary_for_pass(PUBLICATION, is_warm);
            summary["effective_workers"] = 1.into();
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: summary.to_string(),
            })
        };
        let (rows, failures) = evaluate_target("polars", &cfg, &run, child).unwrap();
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(rows[2].det, "1w==1w (clamped)");
        assert_eq!(
            nightly_determinism(nightly_effective_workers(&rows, 10)),
            "cold 1w==warm 1w"
        );
    }

    const PUBLICATION: &str = "1\n2\n";
    const REORDERED: &str = "2\n1\n";

    fn child_summary_for_pass(stream: &str, warm: bool) -> serde_json::Value {
        let one = crate::sha256_sorted_paths(["src/a.rs"]);
        let empty = crate::sha256_sorted_paths(std::iter::empty::<&str>());
        serde_json::json!({
            "effective_workers": 10,
            "rules_loaded": 1,
            "files_listed": 1,
            "files_selected": 1,
            "selected_paths_sha256": one,
            "live_paths_sha256": if warm { empty.clone() } else { one.clone() },
            "replayed_paths_sha256": if warm { one } else { empty },
            "rows_emitted": 2,
            "wall_ms": 1.0,
            "cpu_ms": 1.0,
            "proc_wall_s": 0.001,
            "proc_cpu_s": 0.001,
            "peak_rss_mb": 1.0,
            "unknowns": 0,
            "unread": 0,
            "tally_reads": if warm { 0 } else { 1 },
            "tally_files": if warm { 0 } else { 1 },
            "tally_evaluated": if warm { 0 } else { 1 },
            "cache_replayed": if warm { 1 } else { 0 },
            "warm_cache_loaded": if warm { 1 } else { 0 },
            "warm_cache_created": if warm { 0 } else { 1 },
            "tally_refused_files": 0,
            "tally_refused": 0,
            "refused_files": [],
            "sha256_all": format!("{:x}", Sha256::digest(PUBLICATION)),
            "sha256_dedup": format!("{:x}", Sha256::digest(PUBLICATION)),
            "sha256_unsorted": format!("{:x}", Sha256::digest(stream)),
        })
    }

    fn set_pass_paths(s: &mut serde_json::Value, paths: &[&str], warm: bool) {
        let sha = crate::sha256_sorted_paths(paths.iter().copied());
        let empty = crate::sha256_sorted_paths(std::iter::empty::<&str>());
        s["selected_paths_sha256"] = sha.clone().into();
        s["live_paths_sha256"] = if warm { empty.clone() } else { sha.clone() }.into();
        s["replayed_paths_sha256"] = if warm { sha } else { empty }.into();
    }

    fn child_summary(stream: &str) -> serde_json::Value {
        child_summary_for_pass(stream, false)
    }

    #[test]
    fn summary_rejects_missing_counters_and_refusal_accounting() {
        for required in [
            "files_selected",
            "selected_paths_sha256",
            "live_paths_sha256",
            "replayed_paths_sha256",
            "sha256_dedup",
            "unknowns",
            "unread",
            "tally_reads",
            "tally_files",
            "tally_evaluated",
            "cache_replayed",
            "tally_refused_files",
            "tally_refused",
            "refused_files",
            "proc_wall_s",
            "proc_cpu_s",
            "peak_rss_mb",
        ] {
            let mut summary = child_summary(PUBLICATION);
            summary.as_object_mut().unwrap().remove(required);
            let err = parse_summary(&summary.to_string(), "cold")
                .expect_err(&format!("missing {required} must fail parse_summary"));
            assert!(err.contains(required), "{required}: {err}");
        }

        let mut bad_refused = child_summary(PUBLICATION);
        bad_refused["tally_refused_files"] = 2.into();
        bad_refused["tally_refused"] = 2.into();
        bad_refused["refused_files"] = serde_json::json!(["a.py", "b.py"]);
        assert!(
            parse_summary(&bad_refused.to_string(), "cold").is_err(),
            "tally_refused_files > files_selected must fail"
        );

        let mut mismatch_refused_paths = child_summary(PUBLICATION);
        mismatch_refused_paths["tally_refused_files"] = 1.into();
        mismatch_refused_paths["tally_refused"] = 1.into();
        mismatch_refused_paths["refused_files"] = serde_json::json!([]);
        assert!(
            parse_summary(&mismatch_refused_paths.to_string(), "cold").is_err(),
            "refused_files len mismatch must fail"
        );
    }

    #[test]
    fn summary_requires_a_valid_publication_hash() {
        let mut summary = child_summary(PUBLICATION);
        parse_summary(&summary.to_string(), "cold").expect("valid summary");
        summary.as_object_mut().unwrap().remove("sha256_unsorted");
        for invalid in [
            None,
            Some("a".repeat(63)),
            Some("z".repeat(64)),
            Some("A".repeat(64)),
        ] {
            if let Some(hash) = invalid {
                summary["sha256_unsorted"] = hash.into();
            }
            let err = parse_summary(&summary.to_string(), "cold").unwrap_err();
            assert!(err.contains("sha256_unsorted"), "{err}");
        }
    }

    #[test]
    fn budgets_reject_invalid_publication_pins() {
        let budgets = fs::read_to_string("../budgets.toml").unwrap();
        let config: BudgetsFile = toml::from_str(&budgets).expect("valid budgets");
        let pin = config.targets["polars"].sha256_unsorted.as_ref().unwrap();
        for invalid in [
            "a".repeat(63),
            "a".repeat(65),
            "A".repeat(64),
            "g".repeat(64),
        ] {
            let err = toml::from_str::<BudgetsFile>(&budgets.replace(pin, &invalid))
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("sha256_unsorted") && err.contains("64 lowercase hex"),
                "{err}"
            );
        }
    }

    // Keep sorted results and timing fixed while varying the publication evidence.
    fn publication_gate(
        pin: Option<&str>,
        oracle: Option<&str>,
        evidence: bool,
        summaries: [&str; 3],
    ) -> (Vec<GateRow>, Vec<String>) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        let mut budgets: BudgetsFile =
            toml::from_str(&fs::read_to_string("../budgets.toml").unwrap()).unwrap();
        let mut cfg = budgets.targets.remove("polars").unwrap();
        cfg.repo_path_override = Some(dir.to_owned());
        cfg.expected_rules = Some(1);
        cfg.sha256_unsorted = pin.map(|data| format!("{:x}", Sha256::digest(data)));
        cfg.unsorted_oracle_rel = oracle.map(|data| {
            fs::write(dir.join("oracle"), data).unwrap();
            "oracle".to_owned()
        });
        let run = GateRun {
            binary: dir,
            gate_dir: dir,
            evidence_root: evidence.then_some(dir),
            targets_cache: dir,
            py_pack: dir,
            rs_pack: dir,
            ts_pack: dir,
            workers: 10,
            include_1w: true,
            include_incremental: false,
            incremental_scope: "file",
            work_dir: dir,
            multiworker_wall_scale: 1.0,
            single_wall_scale: 1.0,
        };
        let mut streams = summaries.into_iter();
        let child = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], PUBLICATION).unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut summary = child_summary_for_pass(streams.next().unwrap(), is_warm);
            if args.windows(2).any(|pair| pair == ["--workers", "1"]) {
                summary["effective_workers"] = 1.into();
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: summary.to_string(),
            })
        };
        evaluate_target("test", &cfg, &run, child).expect("keep target rows")
    }

    #[test]
    fn publication_pins_are_independent() {
        for (pin, oracle) in [
            (Some(PUBLICATION), None),
            (None, Some(PUBLICATION)),
            (Some(PUBLICATION), Some(PUBLICATION)),
        ] {
            let (rows, failures) = publication_gate(pin, oracle, true, [PUBLICATION; 3]);
            assert!(failures.is_empty(), "{failures:?}");
            assert_eq!(rows.len(), 3);
            assert!(rows.iter().all(|row| row.ok));
        }
        for (pin, oracle, evidence, reason) in [
            (
                REORDERED,
                PUBLICATION,
                true,
                "unsorted oracle SHA-256 mismatch",
            ),
            (
                PUBLICATION,
                REORDERED,
                true,
                "publication mismatch at index 0",
            ),
            (PUBLICATION, PUBLICATION, false, "evidence root missing"),
        ] {
            let (rows, failures) =
                publication_gate(Some(pin), Some(oracle), evidence, [PUBLICATION; 3]);
            assert_eq!(rows.len(), 3);
            assert!(!rows[0].ok && rows[1].ok && rows[2].ok);
            assert_eq!(failures.len(), 1);
            assert!(failures[0].contains(reason), "{failures:?}");
        }
    }

    #[test]
    fn publication_hash_mismatch_fails_the_affected_pass() {
        for (index, reason) in [(0, "cold 10w"), (1, "warm 10w"), (2, "cold 1w")] {
            let mut summaries = [PUBLICATION; 3];
            summaries[index] = REORDERED;
            let (rows, failures) = publication_gate(Some(PUBLICATION), None, true, summaries);
            assert_eq!(failures.len(), 1, "{failures:?}");
            assert!(
                failures[0].contains(reason) && failures[0].contains("SHA-256 mismatch"),
                "{failures:?}"
            );
            assert!(!rows[index].ok);
            if index != 1 {
                assert_eq!(
                    rows[index].sha256_unsorted,
                    format!("{:x}", Sha256::digest(PUBLICATION))
                );
            }
            assert_eq!(rows.iter().filter(|row| !row.ok).count(), 1);
        }
    }

    #[test]
    fn identical_publications_pass_including_empty_and_repeated_rows() {
        for stream in ["", "a\nb\na\n"] {
            assert_eq!(compare_publications(stream, stream), Ok(()));
        }
    }

    #[test]
    fn reordered_multiset_passes_sorted_parity_but_fails_at_first_publication_difference() {
        let a = r#"{"rule":"a","file":"lib.rs","start":1,"end":2}"#;
        let b = r#"{"rule":"b","file":"lib.rs","start":3,"end":4}"#;
        let actual = [a, b, a].map(str::to_owned);
        let oracle = [a, a, b].map(str::to_owned);
        assert!(compare_finding_lines(&actual, &oracle, false).exact_match);
        assert!(!compare_finding_lines(&actual[..2], &oracle, false).exact_match);
        let err = compare_publications(&format!("{a}\n{b}\n{a}\n"), &format!("{a}\n{a}\n{b}\n"))
            .expect_err("reordered publication");
        assert_eq!(
            err,
            format!(
                "unsorted publication mismatch at index 1 (zero-based): actual={b} expected={a}"
            )
        );
    }

    #[test]
    fn publication_compares_exact_bytes_and_reports_the_first_missing_row() {
        let err = compare_publications("a\n", "a\na\n").expect_err("short stream");
        assert!(err.contains("index 1"));
        assert!(err.contains("actual=<end of stream> expected=a"));
        assert!(compare_publications("a\na\n", "a\n").is_err());
        assert!(compare_publications("a", "a\n").is_err());
        assert!(compare_publications("a\r\n", "a\n").is_err());
    }

    #[test]
    fn compare_finding_lines_counts_missing_extra_and_dedup() {
        let a = vec![
            String::from(r#"{"rule":"A","file":"f.py","start":0,"end":1}"#),
            String::from(r#"{"rule":"A","file":"f.py","start":0,"end":1}"#),
            String::from(r#"{"rule":"B","file":"f.py","start":2,"end":3}"#),
        ];
        let o = vec![
            String::from(r#"{"rule":"A","file":"f.py","start":0,"end":1}"#),
            String::from(r#"{"rule":"C","file":"f.py","start":4,"end":5}"#),
        ];
        let exact = compare_finding_lines(&a, &o, false);
        assert!(!exact.exact_match);
        assert_eq!((exact.missing, exact.extra), (1, 2));
        let dedup = compare_finding_lines(&a, &o, true);
        assert_eq!((dedup.missing, dedup.extra), (1, 1));
    }

    #[test]
    fn warm_replay_fails_when_zero_hit_file_is_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        fs::write(dir.join("src/b.rs"), "fn b() {}\n").unwrap();
        let mut budgets: BudgetsFile =
            toml::from_str(&fs::read_to_string("../budgets.toml").unwrap()).unwrap();
        let mut cfg = budgets.targets.remove("polars").unwrap();
        cfg.repo_path_override = Some(dir.to_owned());
        cfg.expected_rules = Some(1);
        cfg.sha256_unsorted = None;
        cfg.unsorted_oracle_rel = None;
        let run = GateRun {
            binary: dir,
            gate_dir: dir,
            evidence_root: Some(dir),
            targets_cache: dir,
            py_pack: dir,
            rs_pack: dir,
            ts_pack: dir,
            workers: 2,
            include_1w: false,
            include_incremental: false,
            incremental_scope: "file",
            work_dir: dir,
            multiworker_wall_scale: 1.0,
            single_wall_scale: 1.0,
        };
        let child = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], PUBLICATION).unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut summary = child_summary_for_pass(PUBLICATION, is_warm);
            if !is_warm {
                // Cold processed 2 files (1 hit-producing + 1 zero-hit).
                summary["files_listed"] = 2.into();
                summary["files_selected"] = 2.into();
                set_pass_paths(&mut summary, &["src/a.rs", "src/b.rs"], false);
                summary["tally_reads"] = 2.into();
                summary["tally_files"] = 2.into();
                summary["tally_evaluated"] = 2.into();
            } else {
                // Warm silently dropped the zero-hit file: files_listed=1, cache_replayed=1.
                summary["files_listed"] = 1.into();
                summary["files_selected"] = 1.into();
                set_pass_paths(&mut summary, &["src/a.rs"], true);
                summary["cache_replayed"] = 1.into();
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: summary.to_string(),
            })
        };
        let (rows, failures) = evaluate_target("drop-zero-hit", &cfg, &run, child).unwrap();
        assert!(!rows[1].ok, "warm pass dropping a zero-hit file must fail");
        assert!(
            failures
                .iter()
                .any(|f| f.contains("warm")
                    && (f.contains("determinism") || f.contains("cache miss"))),
            "expected warm failure when zero-hit file is dropped, got {failures:?}"
        );
    }

    #[test]
    fn oxlint_refusal_fixture_still_enforces_ceiling_on_unexpected_refusals() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(
            dir.join("expected-errors.jsonl"),
            "{\"file\":\"bad.js\",\"message\":\"syntax error\",\"spans\":[]}\n",
        )
        .unwrap();
        let mut budgets: BudgetsFile =
            toml::from_str(&fs::read_to_string("../budgets.toml").unwrap()).unwrap();
        let mut cfg = budgets.targets.remove("polars").unwrap();
        cfg.repo_path_override = Some(dir.to_owned());
        cfg.expected_rules = Some(1);
        cfg.sha256_unsorted = None;
        cfg.unsorted_oracle_rel = None;
        cfg.oxlint_input_errors = Some(String::from("expected-errors.jsonl"));
        cfg.max_refused_files = 0;
        let run = GateRun {
            binary: dir,
            gate_dir: dir,
            evidence_root: Some(dir),
            targets_cache: dir,
            py_pack: dir,
            rs_pack: dir,
            ts_pack: dir,
            workers: 2,
            include_1w: false,
            include_incremental: false,
            incremental_scope: "file",
            work_dir: dir,
            multiworker_wall_scale: 1.0,
            single_wall_scale: 1.0,
        };

        let repo_two = dir.join("repo_two");
        fs::create_dir_all(&repo_two).unwrap();
        fs::write(repo_two.join("a.rs"), "fn a() {}\n").unwrap();
        fs::write(repo_two.join("b.rs"), "fn b() {}\n").unwrap();
        cfg.repo_path_override = Some(repo_two);

        // 1. Only the expected Oxlint refusal -> PASSES.
        let child_expected = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], PUBLICATION).unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass(PUBLICATION, is_warm);
            s["files_listed"] = 2.into();
            s["files_selected"] = 2.into();
            set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
            if is_warm {
                s["cache_replayed"] = 2.into();
            } else {
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 1.into();
            }
            s["tally_refused_files"] = 1.into();
            s["tally_refused"] = 1.into();
            s["refused_files"] = serde_json::json!(["bad.js"]);
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows_ok, failures_ok) =
            evaluate_target("oxlint-expected", &cfg, &run, child_expected).unwrap();
        assert!(failures_ok.is_empty(), "{failures_ok:?}");
        assert!(rows_ok.iter().all(|r| r.ok));

        let repo_three = dir.join("repo_three");
        fs::create_dir_all(&repo_three).unwrap();
        fs::write(repo_three.join("a.rs"), "fn a() {}\n").unwrap();
        fs::write(repo_three.join("b.rs"), "fn b() {}\n").unwrap();
        fs::write(repo_three.join("c.rs"), "fn c() {}\n").unwrap();
        cfg.repo_path_override = Some(repo_three);

        // 2. Expected refusal PLUS an unexpected refusal on a clean zero-hit file -> FAILS!
        let child_unexpected = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], PUBLICATION).unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass(PUBLICATION, is_warm);
            s["files_listed"] = 3.into();
            s["files_selected"] = 3.into();
            set_pass_paths(&mut s, &["a.rs", "b.rs", "c.rs"], is_warm);
            if is_warm {
                s["cache_replayed"] = 3.into();
            } else {
                s["tally_reads"] = 3.into();
                s["tally_files"] = 3.into();
                s["tally_evaluated"] = 1.into();
            }
            s["tally_refused_files"] = 2.into();
            s["tally_refused"] = 2.into();
            s["refused_files"] = serde_json::json!(["bad.js", "clean_zero_hit.js"]);
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows_bad, failures_bad) =
            evaluate_target("oxlint-unexpected", &cfg, &run, child_unexpected).unwrap();
        assert!(!rows_bad[0].ok);
        assert!(
            failures_bad
                .iter()
                .any(|f| f.contains("unexpected refusals") && f.contains("clean_zero_hit.js")),
            "expected unexpected refusal failure, got {failures_bad:?}"
        );
    }

    #[test]
    fn incremental_file_and_repo_scopes_pass_on_two_file_corpus_with_unchanged_refusal() {
        let tmp = tempfile::tempdir().unwrap();
        let repo_dir = tmp.path().join("repo");
        fs::create_dir_all(&repo_dir).unwrap();
        // Genuine 2-file Python corpus: 1 clean file with an F401 finding + 1 unchanged refused file.
        fs::write(repo_dir.join("clean.py"), "import os\nx = 1\n").unwrap();
        fs::write(repo_dir.join("broken.py"), "def broken(:\n").unwrap();

        let pack_root = locate_repo_root().unwrap().join(
            "projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff",
        );
        let req_path = tmp.path().join("request.json");
        fs::write(
            &req_path,
            serde_json::json!({
                "selected_rules": ["F401"],
                "parser_configuration": "3.12",
                "files": ["clean.py", "broken.py"]
            })
            .to_string(),
        )
        .unwrap();

        let base_cfg = TargetConfig {
            mode: String::from("python"),
            repo_rel: None,
            cache_repo_rel: None,
            repo_path_override: Some(repo_dir.clone()),
            subdir: None,
            files_rel: None,
            request_rel: Some(String::from("request.json")),
            oracle_rel: None,
            unsorted_oracle_rel: None,
            sha256_unsorted: None,
            tastemaker_pack_rel: None,
            subset: None,
            use_python_pack: true,
            use_rust_pack: false,
            use_typescript_pack: false,
            native_oxlint_oracle: false,
            oxlint_input_errors: None,
            expected_rules: Some(418),
            archived_findings: None,
            expected_findings: None,
            require_exact_oracle: false,
            max_oracle_missing: 0,
            max_oracle_extra: 0,
            dedup_compare: false,
            max_unknowns: 0,
            max_refused_files: 1,
            max_cold_10w_wall_s: 30.0,
            max_cold_10w_rss_mb: 4096.0,
            max_warm_10w_wall_s: 30.0,
            max_warm_10w_rss_mb: 4096.0,
            max_cold_1w_wall_s: 30.0,
            max_cold_1w_rss_mb: 4096.0,
            max_inc_1f_wall_s: Some(30.0),
            max_inc_1f_rss_mb: Some(4096.0),
            max_inc_full_wall_s: Some(30.0),
            max_inc_full_rss_mb: Some(4096.0),
        };

        let real_runner = |_: &Path, args: &[String]| match crate::run_cli_args_to_json(args) {
            Ok(lines) => Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stdout: format!("{}\n", lines.join("\n")),
                stderr: String::new(),
            }),
            Err(err) => Ok(ChildRun {
                rc: 1,
                proc_wall_s: 0.0,
                stdout: String::new(),
                stderr: err,
            }),
        };

        // 1. Exercise BOTH `file` (`inc-1f`) and `full` (`inc-full` repo-wide) scopes through `evaluate_target`.
        for scope in ["file", "full"] {
            let work = tmp.path().join(format!("work_{scope}"));
            fs::create_dir_all(&work).unwrap();
            let run = GateRun {
                binary: tmp.path(),
                gate_dir: tmp.path(),
                evidence_root: Some(tmp.path()),
                targets_cache: tmp.path(),
                py_pack: &pack_root,
                rs_pack: &pack_root,
                ts_pack: &pack_root,
                workers: 2,
                include_1w: false,
                include_incremental: true,
                incremental_scope: scope,
                work_dir: &work,
                multiworker_wall_scale: 1.0,
                single_wall_scale: 1.0,
            };
            let (rows, failures) =
                evaluate_target(&format!("py2f-{scope}"), &base_cfg, &run, real_runner).unwrap();
            assert!(
                failures.is_empty(),
                "scope={scope} unexpected failures: {failures:?}"
            );
            assert_eq!(rows.len(), 3, "expected cold + warm + inc rows for {scope}");
            assert!(
                rows.iter().all(|r| r.ok),
                "all rows must pass for scope={scope}: {rows:?}"
            );
            let inc_meta = rows[2].inc_meta.as_ref().expect("inc_meta present");
            assert!(
                inc_meta.warm_cache_reused,
                "warm_cache_reused must be true for {scope}"
            );
            assert_eq!(inc_meta.warm_cache_loaded, 1);
            assert_eq!(inc_meta.warm_cache_created, 0);
            assert_eq!(inc_meta.files_listed, 2);
            if scope == "file" {
                assert_eq!(inc_meta.tally_files, 1);
                assert_eq!(rows[2].refused_files, Some(0));
            } else {
                assert_eq!(rows[2].refused_files, Some(1));
            }
        }

        // 2. Verify profiling parity from TWO IDENTICAL CLONED COPIES of the cold `.ryocache`
        //    directory so neither run contaminates the other's cache state.
        let cold_cache_dir = tmp.path().join("profile_parity_cold_cache");
        let copy_cache_dir = |src: &Path, dst: &Path| {
            fs::create_dir_all(dst).unwrap();
            for entry in fs::read_dir(src).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_file() {
                    fs::copy(entry.path(), dst.join(entry.file_name())).unwrap();
                }
            }
        };
        let make_args = |cache_dir: &Path, extra: &[&str]| -> Vec<String> {
            let mut args = vec![
                String::from("--mode"),
                String::from("python"),
                String::from("--repo-root"),
                repo_dir.display().to_string(),
                String::from("--python-pack"),
                pack_root.display().to_string(),
                String::from("--request-json"),
                req_path.display().to_string(),
                String::from("--cache-dir"),
                cache_dir.display().to_string(),
                String::from("--workers"),
                String::from("1"),
            ];
            for e in extra {
                args.push((*e).to_owned());
            }
            args
        };
        let cold_json = crate::run_cli_args_to_json(&make_args(&cold_cache_dir, &[])).unwrap();
        let cold_sum = parse_summary(&cold_json[0], "cold-parity").unwrap();
        assert_eq!(cold_sum.warm_cache_loaded, Some(0));
        assert_eq!(cold_sum.warm_cache_created, Some(1));

        for scope in ["file", "full"] {
            let cache_off = tmp.path().join(format!("profile_parity_{scope}_off"));
            let cache_on = tmp.path().join(format!("profile_parity_{scope}_on"));
            copy_cache_dir(&cold_cache_dir, &cache_off);
            copy_cache_dir(&cold_cache_dir, &cache_on);

            let inc_off_json = crate::run_cli_args_to_json(&make_args(
                &cache_off,
                &[
                    "--incremental-edit-one-file",
                    "--incremental-scope",
                    scope,
                    "--incremental-file",
                    "clean.py",
                ],
            ))
            .unwrap();
            let inc_off = parse_summary(&inc_off_json[0], &format!("inc-{scope}-off")).unwrap();

            let inc_on_json = crate::run_cli_args_to_json(&make_args(
                &cache_on,
                &[
                    "--incremental-edit-one-file",
                    "--incremental-scope",
                    scope,
                    "--incremental-file",
                    "clean.py",
                    "--profile-stages",
                ],
            ))
            .unwrap();
            let inc_on = parse_summary(&inc_on_json[0], &format!("inc-{scope}-on")).unwrap();

            assert_eq!(inc_off.warm_cache_loaded, Some(1));
            assert_eq!(inc_off.warm_cache_created, Some(0));
            assert_eq!(inc_on.warm_cache_loaded, Some(1));
            assert_eq!(inc_on.warm_cache_created, Some(0));
            assert_eq!(inc_off.tally_evaluated, inc_on.tally_evaluated);
            assert_eq!(inc_off.cache_replayed, inc_on.cache_replayed);
            assert_eq!(inc_off.files_selected, inc_on.files_selected);
            assert_eq!(inc_off.selected_paths_sha256, inc_on.selected_paths_sha256);
            assert_eq!(inc_off.sha256_dedup, inc_on.sha256_dedup);
            if scope == "file" {
                assert_eq!(inc_off.files_selected, 1);
                assert_eq!(inc_off.tally_evaluated, 1);
            } else {
                assert_eq!(inc_off.files_selected, 2);
                assert_eq!(inc_off.tally_evaluated, 1);
            }
        }
    }

    #[test]
    fn gate_rejects_warm_path_swap_unpinned_edit_missing_dump_and_disappeared_refusal() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();
        fs::write(dir.join("b.rs"), "fn b() {}\n").unwrap();
        fs::write(
            dir.join("expected-errors.jsonl"),
            "{\"file\":\"bad.js\",\"message\":\"syntax error\",\"spans\":[]}\n",
        )
        .unwrap();

        let mut budgets: BudgetsFile =
            toml::from_str(&fs::read_to_string("../budgets.toml").unwrap()).unwrap();
        let mut cfg = budgets.targets.remove("polars").unwrap();
        cfg.repo_path_override = Some(dir.to_owned());
        cfg.expected_rules = Some(1);
        cfg.sha256_unsorted = None;
        cfg.unsorted_oracle_rel = None;

        // 1. Warm replay replacing zero-hit file `b.rs` with duplicate `a.rs` fails via `selected_paths_sha256`.
        let work1 = dir.join("work_warm_swap");
        fs::create_dir_all(&work1).unwrap();
        let run1 = GateRun {
            binary: dir,
            gate_dir: dir,
            evidence_root: Some(dir),
            targets_cache: dir,
            py_pack: dir,
            rs_pack: dir,
            ts_pack: dir,
            workers: 2,
            include_1w: false,
            include_incremental: false,
            incremental_scope: "file",
            work_dir: &work1,
            multiworker_wall_scale: 1.0,
            single_wall_scale: 1.0,
        };
        let child_swap = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], PUBLICATION).unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass(PUBLICATION, is_warm);
            s["files_listed"] = 2.into();
            s["files_selected"] = 2.into();
            if is_warm {
                s["cache_replayed"] = 2.into();
                set_pass_paths(&mut s, &["a.rs", "a.rs"], true);
            } else {
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
                set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows1, failures1) = evaluate_target("warm-swap", &cfg, &run1, child_swap).unwrap();
        assert!(!rows1[1].ok);
        assert!(
            failures1
                .iter()
                .any(|f| f.contains("selected_paths_sha256 mismatch")),
            "expected selected_paths_sha256 mismatch, got {failures1:?}"
        );

        // 2. Oxlint refusal fixture fails closed when an expected refusal silently disappears.
        let mut cfg_ref = cfg.clone();
        cfg_ref.oxlint_input_errors = Some(String::from("expected-errors.jsonl"));
        cfg_ref.max_refused_files = 0;
        let work2 = dir.join("work_missing_ref");
        fs::create_dir_all(&work2).unwrap();
        let run2 = GateRun {
            work_dir: &work2,
            ..run1
        };
        let child_no_refusal = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], PUBLICATION).unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass(PUBLICATION, is_warm);
            s["files_listed"] = 2.into();
            s["files_selected"] = 2.into();
            set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
            if is_warm {
                s["cache_replayed"] = 2.into();
            } else {
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows2, failures2) =
            evaluate_target("missing-refusal", &cfg_ref, &run2, child_no_refusal).unwrap();
        assert!(!rows2[0].ok);
        assert!(
            failures2
                .iter()
                .any(|f| f.contains("missing expected oxlint refusals") && f.contains("bad.js")),
            "expected missing oxlint refusal failure, got {failures2:?}"
        );

        // 3. Incremental 1f child that substitutes an unpinned `edited_file` AND omits dump file fails closed.
        let work3 = dir.join("work_inc_pin");
        fs::create_dir_all(&work3).unwrap();
        let run3 = GateRun {
            include_incremental: true,
            incremental_scope: "file",
            work_dir: &work3,
            ..run1
        };
        let single_hit_a = "{\"rule\":\"R\",\"file\":\"a.rs\",\"start\":0,\"end\":2}\n";
        let child_inc_cheat = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], single_hit_a).unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
                fs::create_dir_all(&pair[1]).unwrap();
                fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
            }
            let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
            if !is_inc && let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
                fs::write(&pair[1], single_hit_a).unwrap();
            }
            let is_warm = !is_inc
                && args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass(single_hit_a, is_warm);
            s["rows_emitted"] = 1.into();
            s["sha256_all"] = format!("{:x}", Sha256::digest(single_hit_a)).into();
            s["sha256_dedup"] = format!("{:x}", Sha256::digest(single_hit_a)).into();
            s["files_listed"] = 2.into();
            if is_inc {
                // Cheat: ignore caller's `--incremental-file a.rs`, report `b.rs`, and skip writing `--dump-jsonl`!
                s["files_selected"] = 1.into();
                s["edited_file"] = "b.rs".into();
                set_pass_paths(&mut s, &["b.rs"], false);
                s["warm_cache_loaded"] = 1.into();
                s["warm_cache_created"] = 0.into();
            } else {
                s["files_selected"] = 2.into();
                set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
                if is_warm {
                    s["cache_replayed"] = 2.into();
                } else {
                    s["tally_reads"] = 2.into();
                    s["tally_files"] = 2.into();
                    s["tally_evaluated"] = 2.into();
                }
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows3, failures3) =
            evaluate_target("inc-cheat", &cfg, &run3, child_inc_cheat).unwrap();
        assert!(!rows3[2].ok);
        assert!(
            failures3
                .iter()
                .any(|f| f.contains("edited_file mismatch") && f.contains("a.rs")),
            "expected pinned edited_file mismatch, got {failures3:?}"
        );
        assert!(
            failures3
                .iter()
                .any(|f| f.contains("selected_paths_sha256 mismatch")),
            "expected selected_paths_sha256 mismatch, got {failures3:?}"
        );
        assert!(
            failures3
                .iter()
                .any(|f| f.contains("failed to read incremental dump")),
            "expected missing incremental dump failure, got {failures3:?}"
        );
    }

    #[test]
    fn gate_enforces_independent_cold_inventory_unconditional_zero_hit_edit_and_full_dump_parity() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let repo = dir.join("repo");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("a.rs"), "fn a() {}\n").unwrap();
        fs::write(repo.join("b.rs"), "fn b() {}\n").unwrap();

        let mut budgets: BudgetsFile =
            toml::from_str(&fs::read_to_string("../budgets.toml").unwrap()).unwrap();
        let mut cfg = budgets.targets.remove("polars").unwrap();
        cfg.repo_path_override = Some(repo.clone());
        cfg.expected_rules = Some(1);
        cfg.sha256_unsorted = None;
        cfg.unsorted_oracle_rel = None;

        // 1. R5.05 A: Consistent selection bug across BOTH cold and warm (selecting `a.rs` twice
        //    instead of `a.rs` + `b.rs`) fails closed against parent gate's independent inventory.
        let work_a = dir.join("work_r505a");
        fs::create_dir_all(&work_a).unwrap();
        let run_a = GateRun {
            binary: dir,
            gate_dir: dir,
            evidence_root: Some(dir),
            targets_cache: dir,
            py_pack: dir,
            rs_pack: dir,
            ts_pack: dir,
            workers: 2,
            include_1w: false,
            include_incremental: false,
            incremental_scope: "file",
            work_dir: &work_a,
            multiworker_wall_scale: 1.0,
            single_wall_scale: 1.0,
        };
        let child_consistent_dup = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], "").unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
                fs::write(&pair[1], "").unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass("", is_warm);
            s["rows_emitted"] = 0.into();
            s["sha256_all"] = format!("{:x}", Sha256::digest(b"")).into();
            s["sha256_dedup"] = format!("{:x}", Sha256::digest(b"")).into();
            s["files_listed"] = 2.into();
            s["files_selected"] = 2.into();
            // Both cold and warm consistently report [a.rs, a.rs] instead of [a.rs, b.rs]!
            set_pass_paths(&mut s, &["a.rs", "a.rs"], is_warm);
            if is_warm {
                s["cache_replayed"] = 2.into();
            } else {
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows_a, failures_a) =
            evaluate_target("r505a-dup", &cfg, &run_a, child_consistent_dup).unwrap();
        assert!(
            !rows_a[0].ok,
            "cold pass must fail against parent inventory"
        );
        assert!(
            failures_a
                .iter()
                .any(|f| f.contains("cold") && f.contains("workload selection mismatch")),
            "expected cold workload selection mismatch, got {failures_a:?}"
        );

        // 2. R5.05 B (zero-finding workload): Parent unconditionally pins the first deterministic
        //    eligible file (`a.rs`) via `--incremental-file` even when cold emitted 0 findings,
        //    and fails closed if child reports a different `edited_file`.
        let work_b = dir.join("work_r505b");
        fs::create_dir_all(&work_b).unwrap();
        let run_b = GateRun {
            include_incremental: true,
            incremental_scope: "file",
            work_dir: &work_b,
            ..run_a
        };
        let mut saw_pinned_arg: Option<String> = None;
        let child_zero_findings = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], "").unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
                fs::write(&pair[1], "").unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
                fs::create_dir_all(&pair[1]).unwrap();
                fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
            }
            let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
            if is_inc {
                saw_pinned_arg = args
                    .windows(2)
                    .find(|pair| pair[0] == "--incremental-file")
                    .map(|pair| pair[1].clone());
            }
            let is_warm = !is_inc
                && args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass("", is_warm);
            s["rows_emitted"] = 0.into();
            s["sha256_all"] = format!("{:x}", Sha256::digest(b"")).into();
            s["sha256_dedup"] = format!("{:x}", Sha256::digest(b"")).into();
            s["files_listed"] = 2.into();
            if is_inc {
                s["files_selected"] = 1.into();
                s["edited_file"] = "b.rs".into(); // violates parent's pinned `a.rs`
                set_pass_paths(&mut s, &["b.rs"], false);
                s["warm_cache_loaded"] = 1.into();
                s["warm_cache_created"] = 0.into();
            } else {
                s["files_selected"] = 2.into();
                set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
                if is_warm {
                    s["cache_replayed"] = 2.into();
                } else {
                    s["tally_reads"] = 2.into();
                    s["tally_files"] = 2.into();
                    s["tally_evaluated"] = 2.into();
                }
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows_b, failures_b) =
            evaluate_target("r505b-zero", &cfg, &run_b, child_zero_findings).unwrap();
        assert_eq!(
            saw_pinned_arg.as_deref(),
            Some("a.rs"),
            "parent must unconditionally pass --incremental-file on zero-finding workloads"
        );
        assert!(!rows_b[2].ok);
        assert!(
            failures_b
                .iter()
                .any(|f| f.contains("edited_file mismatch") && f.contains("a.rs")),
            "expected edited_file mismatch on zero-finding workload, got {failures_b:?}"
        );

        // 2b. R5.05 B (no eligible file): A zero-finding workload with zero comment-safe files
        //     must fail closed in the parent gate WITHOUT invoking the incremental child!
        let empty_repo = dir.join("empty_repo");
        fs::create_dir_all(&empty_repo).unwrap();
        let mut cfg_empty = cfg.clone();
        cfg_empty.repo_path_override = Some(empty_repo);
        let work_b2 = dir.join("work_r505b_none");
        fs::create_dir_all(&work_b2).unwrap();
        let run_b2 = GateRun {
            work_dir: &work_b2,
            ..run_b
        };
        let mut inc_invoked = false;
        let child_empty = |_: &Path, args: &[String]| {
            if args.iter().any(|a| a == "--incremental-edit-one-file") {
                inc_invoked = true;
            }
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], "").unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
                fs::write(&pair[1], "").unwrap();
            }
            let is_warm = args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass("", is_warm);
            s["rows_emitted"] = 0.into();
            s["sha256_all"] = format!("{:x}", Sha256::digest(b"")).into();
            s["sha256_dedup"] = format!("{:x}", Sha256::digest(b"")).into();
            s["files_listed"] = 0.into();
            s["files_selected"] = 0.into();
            set_pass_paths(&mut s, &[], is_warm);
            s["tally_reads"] = 0.into();
            s["tally_files"] = 0.into();
            s["tally_evaluated"] = 0.into();
            s["cache_replayed"] = 0.into();
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows_b2, failures_b2) =
            evaluate_target("r505b-none", &cfg_empty, &run_b2, child_empty).unwrap();
        assert!(
            !inc_invoked,
            "parent must not invoke incremental child when no eligible file exists"
        );
        assert!(!rows_b2[2].ok);
        assert!(
            failures_b2
                .iter()
                .any(|f| f.contains("could not select an eligible comment-safe file")),
            "expected no-eligible-file failure, got {failures_b2:?}"
        );

        // 3. R5.05 C: Full-scope incremental run fails closed when dump is missing OR when dump
        //    contents diverge from cold dump even if summary counts/hashes claim parity!
        let cold_hit = "{\"rule\":\"R\",\"file\":\"a.rs\",\"start\":0,\"end\":2}\n";
        let spoofed_inc_hit = "{\"rule\":\"R\",\"file\":\"b.rs\",\"start\":0,\"end\":2}\n";
        for (case_name, write_inc_dump, expected_err) in [
            ("r505c-missing", None, "failed to read incremental dump"),
            (
                "r505c-mismatch",
                Some(spoofed_inc_hit),
                "canonical dump line-for-line mismatch",
            ),
        ] {
            let work_c = dir.join(format!("work_{case_name}"));
            fs::create_dir_all(&work_c).unwrap();
            let run_c = GateRun {
                include_incremental: true,
                incremental_scope: "full",
                work_dir: &work_c,
                ..run_a
            };
            let child_full_cheat = |_: &Path, args: &[String]| {
                if let Some(pair) = args
                    .windows(2)
                    .find(|pair| pair[0] == "--dump-unsorted-jsonl")
                {
                    fs::write(&pair[1], cold_hit).unwrap();
                }
                if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
                    fs::create_dir_all(&pair[1]).unwrap();
                    fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
                }
                let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
                if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
                    if !is_inc {
                        fs::write(&pair[1], cold_hit).unwrap();
                    } else if let Some(contents) = write_inc_dump {
                        fs::write(&pair[1], contents).unwrap();
                    }
                }
                let is_warm = !is_inc
                    && args.iter().any(|a| a == "--cache-dir")
                    && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
                let mut s = child_summary_for_pass(cold_hit, is_warm);
                s["rows_emitted"] = 1.into();
                s["sha256_all"] = format!("{:x}", Sha256::digest(cold_hit)).into();
                s["sha256_dedup"] = format!("{:x}", Sha256::digest(cold_hit)).into();
                s["files_listed"] = 2.into();
                s["files_selected"] = 2.into();
                if is_inc {
                    s["edited_file"] = "a.rs".into();
                    s["selected_paths_sha256"] =
                        crate::sha256_sorted_paths(["a.rs", "b.rs"]).into();
                    s["live_paths_sha256"] = crate::sha256_sorted_paths(["a.rs"]).into();
                    s["replayed_paths_sha256"] = crate::sha256_sorted_paths(["b.rs"]).into();
                    s["tally_reads"] = 1.into();
                    s["tally_files"] = 1.into();
                    s["tally_evaluated"] = 1.into();
                    s["cache_replayed"] = 1.into();
                    s["warm_cache_loaded"] = 1.into();
                    s["warm_cache_created"] = 0.into();
                } else if is_warm {
                    set_pass_paths(&mut s, &["a.rs", "b.rs"], true);
                    s["cache_replayed"] = 2.into();
                } else {
                    set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
                    s["tally_reads"] = 2.into();
                    s["tally_files"] = 2.into();
                    s["tally_evaluated"] = 2.into();
                }
                Ok(ChildRun {
                    rc: 0,
                    proc_wall_s: 0.0,
                    stderr: String::new(),
                    stdout: s.to_string(),
                })
            };
            let (rows_c, failures_c) =
                evaluate_target(case_name, &cfg, &run_c, child_full_cheat).unwrap();
            assert!(!rows_c[2].ok, "{case_name} inc full must fail");
            assert!(
                failures_c.iter().any(|f| f.contains(expected_err)),
                "{case_name}: expected `{expected_err}`, got {failures_c:?}"
            );
        }
    }

    #[test]
    fn r6_26_rejects_wrong_live_file_in_inc_full_non_unit_1w_workers_and_zero_rss() {
        // 1. parse_summary rejects peak_rss_mb == 0.0 as invalid measurement telemetry.
        let mut zero_rss = child_summary(PUBLICATION);
        zero_rss["peak_rss_mb"] = 0.0.into();
        let err_rss = parse_summary(&zero_rss.to_string(), "zero-rss")
            .expect_err("peak_rss_mb == 0.0 must be rejected");
        assert!(err_rss.contains("peak_rss_mb"), "{err_rss}");

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let repo = dir.join("repo");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("a.rs"), "fn a() {}\n").unwrap();
        fs::write(repo.join("b.rs"), "fn b() {}\n").unwrap();

        let mut budgets: BudgetsFile =
            toml::from_str(&fs::read_to_string("../budgets.toml").unwrap()).unwrap();
        let mut cfg = budgets.targets.remove("polars").unwrap();
        cfg.repo_path_override = Some(repo);
        cfg.expected_rules = Some(1);
        cfg.sha256_unsorted = None;
        cfg.unsorted_oracle_rel = None;

        // 2. Full incremental pass with tally_files=1 & cache_replayed=1 that ran the WRONG file
        //    live (`b.rs` live and `a.rs` replayed instead of edited `a.rs` live and `b.rs` replayed)
        //    must fail closed via independent `live_paths_sha256` and `replayed_paths_sha256`!
        let work_inc = dir.join("work_wrong_live");
        fs::create_dir_all(&work_inc).unwrap();
        let run_inc = GateRun {
            binary: dir,
            gate_dir: dir,
            evidence_root: Some(dir),
            targets_cache: dir,
            py_pack: dir,
            rs_pack: dir,
            ts_pack: dir,
            workers: 2,
            include_1w: true,
            include_incremental: true,
            incremental_scope: "full",
            work_dir: &work_inc,
            multiworker_wall_scale: 1.0,
            single_wall_scale: 1.0,
        };
        let cold_hit = "{\"rule\":\"R\",\"file\":\"a.rs\",\"start\":0,\"end\":2}\n";
        let child_wrong_live_and_wrong_1w = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], cold_hit).unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
                fs::write(&pair[1], cold_hit).unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
                fs::create_dir_all(&pair[1]).unwrap();
                fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
            }
            let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
            let is_1w = args
                .windows(2)
                .any(|pair| pair[0] == "--workers" && pair[1] == "1");
            let is_warm = !is_inc
                && !is_1w
                && args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass(cold_hit, is_warm);
            s["rows_emitted"] = 1.into();
            s["sha256_all"] = format!("{:x}", Sha256::digest(cold_hit)).into();
            s["sha256_dedup"] = format!("{:x}", Sha256::digest(cold_hit)).into();
            s["files_listed"] = 2.into();
            s["files_selected"] = 2.into();
            if is_inc {
                // Swap live vs replayed! Claims edited_file="a.rs", tally_files=1, cache_replayed=1,
                // but actually ran `b.rs` live and replayed `a.rs`!
                s["edited_file"] = "a.rs".into();
                s["selected_paths_sha256"] = crate::sha256_sorted_paths(["a.rs", "b.rs"]).into();
                s["live_paths_sha256"] = crate::sha256_sorted_paths(["b.rs"]).into();
                s["replayed_paths_sha256"] = crate::sha256_sorted_paths(["a.rs"]).into();
                s["tally_reads"] = 1.into();
                s["tally_files"] = 1.into();
                s["tally_evaluated"] = 1.into();
                s["cache_replayed"] = 1.into();
                s["warm_cache_loaded"] = 1.into();
                s["warm_cache_created"] = 0.into();
            } else if is_1w {
                // Cheat: 1w determinism pass reports effective_workers=4 instead of 1!
                s["effective_workers"] = 4.into();
                set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
            } else if is_warm {
                set_pass_paths(&mut s, &["a.rs", "b.rs"], true);
                s["cache_replayed"] = 2.into();
            } else {
                set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows, failures) =
            evaluate_target("r6-26", &cfg, &run_inc, child_wrong_live_and_wrong_1w).unwrap();
        assert!(!rows[2].ok, "inc full with swapped live/replayed must fail");
        assert!(!rows[3].ok, "cold 1w with effective_workers != 1 must fail");
        assert!(
            failures
                .iter()
                .any(|f| f.contains("live_paths_sha256 mismatch")),
            "expected live_paths_sha256 mismatch, got {failures:?}"
        );
        assert!(
            failures
                .iter()
                .any(|f| f.contains("replayed_paths_sha256 mismatch")),
            "expected replayed_paths_sha256 mismatch, got {failures:?}"
        );
        assert!(
            failures
                .iter()
                .any(|f| f.contains("effective_workers=4 (expected exact 1)")),
            "expected effective_workers == 1 check failure, got {failures:?}"
        );
    }
}
