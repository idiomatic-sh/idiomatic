//! Pure-Rust E2E parity, determinism, wall-time, Peak RSS, and nightly telemetry gate for Ryo.
//!
//! Replaces the legacy Python orchestrator (`e2e-gate.py`) and oracle helpers (`oxlint_oracle.py`,
//! `ruff_oracle.py`, `torture.py`) directly inside the `e2e-shootout` binary via `e2e-shootout gate`.

mod compare;
mod eval;
mod oxlint;
mod report;
mod ruff;
#[cfg(test)]
mod tests;

use crate::torture;
use eval::GateRun;
use report::{
    format_bmf, nightly_determinism, nightly_effective_workers, print_table, write_reports,
};
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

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
