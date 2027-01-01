//! Pure-Rust Adversarial Torture Suite & N-vs-4N Linearity Gate (`e2e-shootout torture`).
//!
//! Run real and synthetic inputs in isolated processes with a timeout and peak
//! RSS measurement. Compare N and 4N for each pack on the same generated shape.
//! The optional engine edge gate adds targeted stress and replay checks.

mod cases;
mod fixtures;
mod scaling;
#[cfg(test)]
mod tests;

use crate::edge_gate;
use cases::{REAL_CASES, SYNTH_CASES};
use fixtures::LINEARITY_SPECS;
pub(crate) use fixtures::generate_synthetic_torture_fixtures;
use scaling::{run_high_hit_warm_cache_gate, run_parallel_scaling_gate};
use serde::Deserialize;
use std::env;
use std::fmt::{self, Write as _};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const DEFAULT_CORPORA_DIR: &str = "/workspaces/corpora";
const LINEARITY_MIN_MS: f64 = 50.0;
const LINEARITY_MAX_RATIO: f64 = 6.5;
const REAL_MIN_MBPS: f64 = 2.0;
const SYNTH_MIN_MB: f64 = 0.25;
const SYNTH_MIN_MBPS: f64 = 0.25;
const SYNTH_WARN_MBPS: f64 = 1.0;
const SYNTH_ALLOC_MIN_BYTES: u64 = 256 * 1024;
const SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE: f64 = 5_000.0;
const SMALL_FILE_MAX_MB: f64 = 1.0;
const SMALL_FILE_MAX_RSS_MB: f64 = 200.0;
const LARGE_FILE_MIN_MB: f64 = 5.0;
const LARGE_FILE_MAX_RSS_RATIO: f64 = 20.0;
const SCRATCH_RETAIN_CAP: usize = 4_096;

/// Raw JSON summary emitted on stdout by a child `e2e-shootout --profile-stages` run.
#[derive(Debug, Deserialize)]
pub(crate) struct TortureChildMetrics {
    pub(crate) rules_loaded: usize,
    pub(crate) tally_evaluated: usize,
    pub(crate) canonical_dedup_findings: usize,
    pub(crate) tally_refused_files: usize,
    #[serde(default)]
    pub(crate) refused_error: Option<String>,
    pub(crate) sha256_dedup: String,
    pub(crate) cache_replayed: usize,
    #[serde(default)]
    pub(crate) total_alloc_count: u64,
    #[serde(default)]
    pub(crate) total_alloc_bytes: u64,
    pub(crate) peak_rss_mb: f64,
    pub(crate) wall_ms: f64,
    pub(crate) proc_wall_s: f64,
    #[serde(default)]
    pub(crate) bind_ms: f64,
    #[serde(default)]
    pub(crate) compile_ms: f64,
    #[serde(default)]
    pub(crate) parse_ms: f64,
    #[serde(default)]
    pub(crate) projection_ms: f64,
    #[serde(default)]
    pub(crate) semantic_ms: f64,
    #[serde(default)]
    pub(crate) screen_ms: f64,
    #[serde(default)]
    pub(crate) match_ms: f64,
    #[serde(default)]
    pub(crate) publish_ms: f64,
    #[serde(default)]
    pub(crate) flow_ms: f64,
}

impl TortureChildMetrics {
    pub(crate) fn run_ms(&self) -> f64 {
        (self.wall_ms - self.bind_ms - self.compile_ms).max(0.1)
    }

    pub(crate) fn other_ms(&self) -> f64 {
        let run_ms = self.run_ms();
        (run_ms
            - self.parse_ms
            - self.projection_ms
            - self.semantic_ms
            - self.screen_ms
            - self.match_ms
            - self.publish_ms
            - self.flow_ms)
            .max(0.0)
    }

    pub(crate) fn alloc_kb(&self) -> f64 {
        self.total_alloc_bytes as f64 / 1_024.0
    }
}

/// Outcome of executing a child process under a wall-clock timeout.
pub(crate) enum ChildOutcome {
    Finished {
        rc: i32,
        stdout: String,
        stderr: String,
    },
    TimedOut,
}

enum ChildRunError {
    Spawn(std::io::Error),
    MissingStdout,
    MissingStderr,
    Wait(std::io::Error),
}

fn format_child_run_error(binary: &Path, err: ChildRunError) -> String {
    let mut msg = String::with_capacity(96);
    let _ = match err {
        ChildRunError::Spawn(io_err) => {
            write!(&mut msg, "failed to spawn {}: {io_err}", binary.display())
        }
        ChildRunError::MissingStdout => msg.write_str("missing piped child stdout"),
        ChildRunError::MissingStderr => msg.write_str("missing piped child stderr"),
        ChildRunError::Wait(io_err) => {
            write!(&mut msg, "wait failed for {}: {io_err}", binary.display())
        }
    };
    msg
}

enum SingleRunError {
    WriteList(PathBuf, std::io::Error),
    Child(ChildRunError),
    OpenDump(std::io::Error),
}

fn format_single_run_error(binary: &Path, err: SingleRunError) -> String {
    match err {
        SingleRunError::WriteList(path, io_err) => {
            let mut msg = String::with_capacity(96);
            let _ = write!(&mut msg, "failed to write {}: {io_err}", path.display());
            msg
        }
        SingleRunError::Child(child_err) => format_child_run_error(binary, child_err),
        SingleRunError::OpenDump(io_err) => io_err.to_string(),
    }
}

enum ParseMetricsError {
    NoJson,
    BadJson(serde_json::Error),
    NonFiniteOrNegative,
}

impl fmt::Display for ParseMetricsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoJson => f.write_str("no_json"),
            Self::BadJson(err) => write!(f, "bad_json:{err}"),
            Self::NonFiniteOrNegative => f.write_str("bad_json:non_finite_or_negative_metrics"),
        }
    }
}

/// Extract the final JSON summary object line from child stdout without extra I/O buffers.
fn parse_child_metrics_typed(stdout: &str) -> Result<TortureChildMetrics, ParseMetricsError> {
    let mut json_line = None;
    for line in stdout.lines().rev() {
        if line.trim_start().starts_with('{') {
            json_line = Some(line.trim());
            break;
        }
    }
    let Some(line) = json_line else {
        return Err(ParseMetricsError::NoJson);
    };
    let metrics =
        serde_json::from_str::<TortureChildMetrics>(line).map_err(ParseMetricsError::BadJson)?;
    if !metrics.wall_ms.is_finite()
        || metrics.wall_ms < 0.0
        || !metrics.proc_wall_s.is_finite()
        || metrics.proc_wall_s < 0.0
        || !metrics.peak_rss_mb.is_finite()
        || metrics.peak_rss_mb < 0.0
    {
        return Err(ParseMetricsError::NonFiniteOrNegative);
    }
    Ok(metrics)
}

/// Reusable child-process stdout and stderr scratch buffers.
struct ChildIoScratch {
    stdout_buf: Vec<u8>,
    stderr_buf: Vec<u8>,
}

impl ChildIoScratch {
    fn new() -> Self {
        Self {
            stdout_buf: Vec::with_capacity(8 * 1024),
            stderr_buf: Vec::with_capacity(4 * 1024),
        }
    }

    /// Spawn `binary` with `args`, draining stdout/stderr into reusable `self` buffers.
    fn run_child_with_timeout(
        &mut self,
        binary: &Path,
        args: &[String],
        timeout: Duration,
    ) -> Result<ChildOutcome, ChildRunError> {
        let mut child = Command::new(binary)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(ChildRunError::Spawn)?;

        let Some(mut stdout_pipe) = child.stdout.take() else {
            return Err(ChildRunError::MissingStdout);
        };
        let Some(mut stderr_pipe) = child.stderr.take() else {
            return Err(ChildRunError::MissingStderr);
        };

        self.stdout_buf.clear();
        if self.stdout_buf.capacity() > 64 * 1024 {
            self.stdout_buf.shrink_to(64 * 1024);
        }
        self.stderr_buf.clear();
        if self.stderr_buf.capacity() > 64 * 1024 {
            self.stderr_buf.shrink_to(64 * 1024);
        }

        let stdout_buf = &mut self.stdout_buf;
        let stderr_buf = &mut self.stderr_buf;
        let status = thread::scope(
            |scope| -> Result<Option<std::process::ExitStatus>, ChildRunError> {
                let stdout_handle = scope.spawn(|| {
                    drop(stdout_pipe.read_to_end(stdout_buf));
                });
                let stderr_handle = scope.spawn(|| {
                    drop(stderr_pipe.read_to_end(stderr_buf));
                });

                let start = Instant::now();
                let wait_res = loop {
                    match child.try_wait() {
                        Ok(Some(status)) => break Ok(Some(status)),
                        Ok(None) => {
                            if start.elapsed() >= timeout {
                                drop(child.kill());
                                drop(child.wait());
                                break Ok(None);
                            }
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(err) => {
                            drop(child.kill());
                            drop(child.wait());
                            break Err(ChildRunError::Wait(err));
                        }
                    }
                };

                drop(stdout_handle.join());
                drop(stderr_handle.join());
                wait_res
            },
        )?;

        match status {
            Some(st) => Ok(ChildOutcome::Finished {
                rc: st.code().unwrap_or(1),
                stdout: String::from_utf8_lossy(&self.stdout_buf).into_owned(),
                stderr: String::from_utf8_lossy(&self.stderr_buf).into_owned(),
            }),
            None => Ok(ChildOutcome::TimedOut),
        }
    }
}

/// Spawn `binary` with `args`, drain stdout/stderr concurrently, and kill it if `timeout` elapses.
pub(crate) fn run_child_with_timeout(
    binary: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<ChildOutcome, String> {
    ChildIoScratch::new()
        .run_child_with_timeout(binary, args, timeout)
        .map_err(|err| format_child_run_error(binary, err))
}

/// Extract the final JSON summary object line from child stdout.
pub(crate) fn parse_child_metrics(stdout: &str) -> Result<TortureChildMetrics, String> {
    parse_child_metrics_typed(stdout).map_err(|err| err.to_string())
}

/// Scale a fixture item count while clamping to at least 1.
pub(crate) fn scaled(base: usize, scale: f64) -> usize {
    ((base as f64) * scale).round().max(1.0) as usize
}

struct TortureCli {
    enforce: bool,
    skip_linearity: bool,
    skip_real: bool,
    with_edge_gate: bool,
    corpora: PathBuf,
    scale: f64,
    timeout_secs: u64,
}

fn parse_torture_cli(args: &[String]) -> Result<TortureCli, String> {
    let mut cli = TortureCli {
        enforce: false,
        skip_linearity: false,
        skip_real: false,
        with_edge_gate: false,
        corpora: env::var_os("CORPORA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_CORPORA_DIR)),
        scale: 1.0,
        timeout_secs: DEFAULT_TIMEOUT_SECS,
    };

    let mut err_buf = String::with_capacity(96);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--enforce" => cli.enforce = true,
            "--skip-linearity" => cli.skip_linearity = true,
            "--skip-real" => cli.skip_real = true,
            "--with-edge-gate" => cli.with_edge_gate = true,
            "--no-edge-gate" | "--skip-edge-gate" => cli.with_edge_gate = false,
            "--corpora" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    write!(&mut err_buf, "missing value for {arg}").unwrap_or(());
                    return Err(err_buf);
                };
                cli.corpora = PathBuf::from(val);
            }
            "--scale" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    write!(&mut err_buf, "missing value for {arg}").unwrap_or(());
                    return Err(err_buf);
                };
                match raw.parse::<f64>() {
                    Ok(val) if val.is_finite() && val > 0.0 => cli.scale = val,
                    Ok(_) => {
                        write!(&mut err_buf, "--scale must be positive (got {raw})").unwrap_or(());
                        return Err(err_buf);
                    }
                    Err(err) => {
                        write!(&mut err_buf, "invalid --scale {raw}: {err}").unwrap_or(());
                        return Err(err_buf);
                    }
                }
            }
            "--timeout" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    write!(&mut err_buf, "missing value for {arg}").unwrap_or(());
                    return Err(err_buf);
                };
                match raw.parse::<u64>() {
                    Ok(0) => {
                        err_buf.push_str("--timeout must be >= 1");
                        return Err(err_buf);
                    }
                    Ok(val) => cli.timeout_secs = val,
                    Err(err) => {
                        write!(&mut err_buf, "invalid --timeout {raw}: {err}").unwrap_or(());
                        return Err(err_buf);
                    }
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: e2e-shootout torture [--enforce] [--skip-linearity] [--skip-real] [--with-edge-gate] [--corpora <dir>] [--scale <f64>] [--timeout <secs>]"
                );
                std::process::exit(0);
            }
            other => {
                write!(&mut err_buf, "unknown torture argument: {other}").unwrap_or(());
                return Err(err_buf);
            }
        }
        i += 1;
    }
    Ok(cli)
}

enum SingleFileOutcome {
    Metrics(TortureChildMetrics),
    TimedOut,
    ExitCode(i32),
    VerifyFailed(String),
    BadMetrics(ParseMetricsError),
}

impl fmt::Display for SingleFileOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metrics(_) => f.write_str("ok"),
            Self::TimedOut => f.write_str("TIMEOUT"),
            Self::ExitCode(rc) => write!(f, "ERR:{rc}"),
            Self::VerifyFailed(err) => f.write_str(err),
            Self::BadMetrics(err) => write!(f, "ERR:{err}"),
        }
    }
}

enum SuiteFlag {
    MissingCorpus {
        label: &'static str,
        mode: &'static str,
        full_path: PathBuf,
    },
    Timeout {
        label: &'static str,
        mode: &'static str,
        timeout_secs: u64,
    },
    ExitErr {
        label: &'static str,
        mode: &'static str,
        outcome: SingleFileOutcome,
    },
    ZeroRules {
        label: &'static str,
        mode: &'static str,
    },
    ZeroEval {
        label: &'static str,
        mode: &'static str,
    },
    Refused {
        label: &'static str,
        mode: &'static str,
        refused_files: usize,
        refused_error: Option<String>,
    },
    LowMbps {
        label: &'static str,
        mode: &'static str,
        mbps: f64,
        sz_mb: f64,
        run_ms: f64,
    },
    LowSynthMbps {
        label: &'static str,
        mode: &'static str,
        mbps: f64,
        sz_mb: f64,
        run_ms: f64,
    },
    HighSmallRss {
        label: &'static str,
        mode: &'static str,
        rss: f64,
        sz_mb: f64,
    },
    HighRss {
        label: &'static str,
        mode: &'static str,
        rss: f64,
        sz_mb: f64,
    },
    AllocThrash {
        label: &'static str,
        mode: &'static str,
        ratio: f64,
        total_alloc_bytes: u64,
        source_bytes: u64,
    },
    LinearityInvalid {
        shape: &'static str,
        mode: &'static str,
        scale_tag: &'static str,
        rules: usize,
        eval: usize,
        refused: usize,
    },
    NonLinear {
        shape: &'static str,
        mode: &'static str,
        n_small: usize,
        t1: f64,
        n_large: usize,
        t4: f64,
        ratio: f64,
    },
    LinearityFailed {
        shape: &'static str,
        mode: &'static str,
        r1: SingleFileOutcome,
        r4: SingleFileOutcome,
    },
}

impl fmt::Display for SuiteFlag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCorpus {
                label,
                mode,
                full_path,
            } => write!(
                f,
                "MISSING_CORPUS: {label} ({mode}) not found at {}",
                full_path.display()
            ),
            Self::Timeout {
                label,
                mode,
                timeout_secs,
            } => write!(f, "TIMEOUT: {label} ({mode}) exceeded {timeout_secs}s"),
            Self::ExitErr {
                label,
                mode,
                outcome,
            } => match outcome {
                SingleFileOutcome::ExitCode(rc) => {
                    write!(f, "ERR: {label} ({mode}) exited rc={rc}")
                }
                SingleFileOutcome::BadMetrics(err) => {
                    write!(f, "ERR: {label} ({mode}) exited rc={err}")
                }
                SingleFileOutcome::VerifyFailed(err) => {
                    write!(f, "ERR: {label} ({mode}) exited rc={err}")
                }
                other => write!(f, "ERR: {label} ({mode}) exited rc={other}"),
            },
            Self::ZeroRules { label, mode } => {
                write!(f, "ZERO_RULES: {label} ({mode}) loaded 0 rules")
            }
            Self::ZeroEval { label, mode } => {
                write!(f, "ZERO_EVAL: {label} ({mode}) evaluated 0 files")
            }
            Self::Refused {
                label,
                mode,
                refused_files,
                refused_error,
            } => write!(
                f,
                "REFUSED: {label} ({mode}) refused {refused_files} file(s): {refused_error:?}"
            ),
            Self::LowMbps {
                label,
                mode,
                mbps,
                sz_mb,
                run_ms,
            } => write!(
                f,
                "LOW_MBPS: {label} ({mode}) {mbps:.2} MB/s < {REAL_MIN_MBPS:.1} MB/s (size={sz_mb:.2} MB, run={run_ms:.1} ms)"
            ),
            Self::LowSynthMbps {
                label,
                mode,
                mbps,
                sz_mb,
                run_ms,
            } => write!(
                f,
                "LOW_SYNTH_MBPS: {label} ({mode}) {mbps:.2} MB/s < {SYNTH_MIN_MBPS:.2} MB/s (size={sz_mb:.2} MB, run={run_ms:.1} ms)"
            ),
            Self::HighSmallRss {
                label,
                mode,
                rss,
                sz_mb,
            } => write!(
                f,
                "HIGH_SMALL_RSS: {label} ({mode}) {rss:.1} MB > {SMALL_FILE_MAX_RSS_MB:.1} MB (size={sz_mb:.2} MB)"
            ),
            Self::HighRss {
                label,
                mode,
                rss,
                sz_mb,
            } => write!(
                f,
                "HIGH_RSS: {label} ({mode}) {:.1}x > {LARGE_FILE_MAX_RSS_RATIO:.1}x (rss={rss:.1} MB, size={sz_mb:.2} MB)",
                rss / sz_mb
            ),
            Self::AllocThrash {
                label,
                mode,
                ratio,
                total_alloc_bytes,
                source_bytes,
            } => write!(
                f,
                "ALLOC_THRASH: {label} ({mode}) {ratio:.1}x alloc_bytes/source_bytes > ceiling {SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE:.1}x (alloc_bytes={total_alloc_bytes}, source_bytes={source_bytes})"
            ),
            Self::LinearityInvalid {
                shape,
                mode,
                scale_tag,
                rules,
                eval,
                refused,
            } => write!(
                f,
                "ERR: linearity/{shape} ({mode}) {scale_tag} workload invalid (rules={rules}, eval={eval}, refused={refused})"
            ),
            Self::NonLinear {
                shape,
                mode,
                n_small,
                t1,
                n_large,
                t4,
                ratio,
            } => write!(
                f,
                "NON-LINEAR: {shape} ({mode}) t({n_small})={t1:.1}ms, t({n_large})={t4:.1}ms, ratio={ratio:.2}x > {LINEARITY_MAX_RATIO:.1}x"
            ),
            Self::LinearityFailed {
                shape,
                mode,
                r1,
                r4,
            } => write!(
                f,
                "ERR: linearity/{shape} ({mode}) failed (1x={r1}, 4x={r4})"
            ),
        }
    }
}

struct SingleFileRunner {
    binary: PathBuf,
    timeout: Duration,
    timeout_secs: u64,
    skip_real: bool,
    args: Vec<String>,
    list_buf: String,
    list_name_buf: String,
    mbps_buf: String,
    io_scratch: ChildIoScratch,
    flags: Vec<SuiteFlag>,
}

impl SingleFileRunner {
    fn new(binary: PathBuf, timeout_secs: u64, skip_real: bool) -> Self {
        let args = vec![
            String::from("--mode"),
            String::with_capacity(32),
            String::from("--repo-root"),
            String::with_capacity(128),
            String::from("--files-list"),
            String::with_capacity(128),
            String::from("--workers"),
            String::from("1"),
            String::from("--profile-stages"),
            String::from("--dump-jsonl"),
            String::with_capacity(128),
        ];
        Self {
            binary,
            timeout: Duration::from_secs(timeout_secs),
            timeout_secs,
            skip_real,
            args,
            list_buf: String::with_capacity(256),
            list_name_buf: String::with_capacity(64),
            mbps_buf: String::with_capacity(32),
            io_scratch: ChildIoScratch::new(),
            flags: Vec::with_capacity(64),
        }
    }

    fn run_single(
        &mut self,
        mode: &str,
        repo_root: &Path,
        rel_file: &str,
        list_file: &Path,
        expected_references: Option<(&fixtures::LinearitySpec, usize)>,
    ) -> Result<SingleFileOutcome, SingleRunError> {
        self.list_buf.clear();
        if self.list_buf.capacity() > SCRATCH_RETAIN_CAP {
            self.list_buf.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.list_buf.push_str(rel_file);
        self.list_buf.push('\n');
        if let Err(err) = fs::write(list_file, &self.list_buf) {
            return Err(SingleRunError::WriteList(list_file.to_path_buf(), err));
        }

        let mode_slot = &mut self.args[1];
        mode_slot.clear();
        if mode_slot.capacity() > SCRATCH_RETAIN_CAP {
            mode_slot.shrink_to(SCRATCH_RETAIN_CAP);
        }
        mode_slot.push_str(mode);

        let repo_slot = &mut self.args[3];
        repo_slot.clear();
        if repo_slot.capacity() > SCRATCH_RETAIN_CAP {
            repo_slot.shrink_to(SCRATCH_RETAIN_CAP);
        }
        write!(repo_slot, "{}", repo_root.display()).unwrap_or(());

        let list_slot = &mut self.args[5];
        list_slot.clear();
        if list_slot.capacity() > SCRATCH_RETAIN_CAP {
            list_slot.shrink_to(SCRATCH_RETAIN_CAP);
        }
        write!(list_slot, "{}", list_file.display()).unwrap_or(());

        let dump = list_file.with_extension("jsonl");
        let argc = if expected_references.is_some() {
            let dump_slot = &mut self.args[10];
            dump_slot.clear();
            if dump_slot.capacity() > SCRATCH_RETAIN_CAP {
                dump_slot.shrink_to(SCRATCH_RETAIN_CAP);
            }
            write!(dump_slot, "{}", dump.display()).unwrap_or(());
            11
        } else {
            9
        };

        match self
            .io_scratch
            .run_child_with_timeout(&self.binary, &self.args[..argc], self.timeout)
            .map_err(SingleRunError::Child)?
        {
            ChildOutcome::TimedOut => Ok(SingleFileOutcome::TimedOut),
            ChildOutcome::Finished { rc, stdout, .. } => {
                if rc != 0 {
                    return Ok(SingleFileOutcome::ExitCode(rc));
                }
                if let Some((spec, n)) = expected_references {
                    let input = (spec.generator)(n);
                    let output = fs::File::open(dump).map_err(SingleRunError::OpenDump)?;
                    if let Err(error) = fixtures::verify_references(
                        &input,
                        std::io::BufReader::new(output),
                        spec.references,
                        n,
                    ) {
                        return Ok(SingleFileOutcome::VerifyFailed(error));
                    }
                }
                match parse_child_metrics_typed(&stdout) {
                    Ok(metrics) => Ok(SingleFileOutcome::Metrics(metrics)),
                    Err(err) => Ok(SingleFileOutcome::BadMetrics(err)),
                }
            }
        }
    }

    fn run_case(
        &mut self,
        idx: usize,
        label: &'static str,
        mode: &'static str,
        repo: &Path,
        rel: &str,
        tmp_root: &Path,
    ) -> Result<(), SingleRunError> {
        let full = repo.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            println!(
                "| {label} | {mode} | — | — | **MISSING** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
            );
            if !self.skip_real || !label.starts_with("real/") {
                self.flags.push(SuiteFlag::MissingCorpus {
                    label,
                    mode,
                    full_path: full,
                });
            }
            return Ok(());
        };
        let sz_mb = meta.len() as f64 / 1_048_576.0;
        self.list_name_buf.clear();
        if self.list_name_buf.capacity() > SCRATCH_RETAIN_CAP {
            self.list_name_buf.shrink_to(SCRATCH_RETAIN_CAP);
        }
        write!(&mut self.list_name_buf, "case_{idx}.list").unwrap_or(());
        let list_file = tmp_root.join(&self.list_name_buf);

        match self.run_single(mode, repo, rel, &list_file, None)? {
            SingleFileOutcome::TimedOut => {
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **TIMEOUT >{}s** | — | — | — | — | — | — | — | — | — | — | — | — | — |",
                    self.timeout_secs
                );
                self.flags.push(SuiteFlag::Timeout {
                    label,
                    mode,
                    timeout_secs: self.timeout_secs,
                });
            }
            SingleFileOutcome::ExitCode(rc) => {
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **ERR rc={rc}** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
                );
                self.flags.push(SuiteFlag::ExitErr {
                    label,
                    mode,
                    outcome: SingleFileOutcome::ExitCode(rc),
                });
            }
            SingleFileOutcome::BadMetrics(err) => {
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **ERR rc={err}** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
                );
                self.flags.push(SuiteFlag::ExitErr {
                    label,
                    mode,
                    outcome: SingleFileOutcome::BadMetrics(err),
                });
            }
            SingleFileOutcome::VerifyFailed(err) => {
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **ERR rc={err}** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
                );
                self.flags.push(SuiteFlag::ExitErr {
                    label,
                    mode,
                    outcome: SingleFileOutcome::VerifyFailed(err),
                });
            }
            SingleFileOutcome::Metrics(m) => {
                let run_ms = m.run_ms();
                let other_ms = m.other_ms();
                let mbps = if run_ms > 0.0 {
                    sz_mb / (run_ms / 1000.0)
                } else {
                    0.0
                };
                let rss = m.peak_rss_mb;
                let rss_per_mb = rss / sz_mb.max(0.5);
                let is_synerr = label.split_once("synerr").is_some();
                let synth_slow_warn = label.starts_with("synth/")
                    && !is_synerr
                    && sz_mb >= SYNTH_MIN_MB
                    && mbps < SYNTH_WARN_MBPS;
                self.mbps_buf.clear();
                if self.mbps_buf.capacity() > SCRATCH_RETAIN_CAP {
                    self.mbps_buf.shrink_to(SCRATCH_RETAIN_CAP);
                }
                if synth_slow_warn {
                    write!(&mut self.mbps_buf, "{mbps:.1} [WARN]").unwrap_or(());
                } else {
                    write!(&mut self.mbps_buf, "{mbps:.1}").unwrap_or(());
                }
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | {} | {run_ms:.1} | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {other_ms:.1} | {} | {:.1} | {rss:.1} | {rss_per_mb:.1}x | {} |",
                    m.tally_evaluated,
                    self.mbps_buf,
                    m.parse_ms,
                    m.projection_ms,
                    m.semantic_ms,
                    m.screen_ms,
                    m.match_ms,
                    m.publish_ms,
                    m.total_alloc_count,
                    m.alloc_kb(),
                    m.canonical_dedup_findings
                );
                if m.rules_loaded == 0 {
                    self.flags.push(SuiteFlag::ZeroRules { label, mode });
                }
                if !is_synerr {
                    if m.tally_evaluated == 0 {
                        self.flags.push(SuiteFlag::ZeroEval { label, mode });
                    }
                    if m.tally_refused_files > 0 {
                        self.flags.push(SuiteFlag::Refused {
                            label,
                            mode,
                            refused_files: m.tally_refused_files,
                            refused_error: m.refused_error,
                        });
                    }
                }
                if label.starts_with("real/") && sz_mb >= 1.0 && mbps < REAL_MIN_MBPS {
                    self.flags.push(SuiteFlag::LowMbps {
                        label,
                        mode,
                        mbps,
                        sz_mb,
                        run_ms,
                    });
                }
                if label.starts_with("synth/")
                    && !is_synerr
                    && sz_mb >= SYNTH_MIN_MB
                    && mbps < SYNTH_MIN_MBPS
                {
                    self.flags.push(SuiteFlag::LowSynthMbps {
                        label,
                        mode,
                        mbps,
                        sz_mb,
                        run_ms,
                    });
                }
                if label.starts_with("synth/")
                    && sz_mb < SMALL_FILE_MAX_MB
                    && rss > SMALL_FILE_MAX_RSS_MB
                {
                    self.flags.push(SuiteFlag::HighSmallRss {
                        label,
                        mode,
                        rss,
                        sz_mb,
                    });
                }
                if sz_mb >= LARGE_FILE_MIN_MB && (rss / sz_mb) > LARGE_FILE_MAX_RSS_RATIO {
                    self.flags.push(SuiteFlag::HighRss {
                        label,
                        mode,
                        rss,
                        sz_mb,
                    });
                }
                if let Some(ratio) =
                    synth_alloc_thrash_ratio(label, meta.len(), m.total_alloc_bytes)
                {
                    self.flags.push(SuiteFlag::AllocThrash {
                        label,
                        mode,
                        ratio,
                        total_alloc_bytes: m.total_alloc_bytes,
                        source_bytes: meta.len(),
                    });
                }
            }
        }
        Ok(())
    }
}

fn synth_alloc_thrash_ratio(label: &str, source_bytes: u64, total_alloc_bytes: u64) -> Option<f64> {
    if !label.starts_with("synth/") || source_bytes < SYNTH_ALLOC_MIN_BYTES {
        return None;
    }
    let ratio = (total_alloc_bytes as f64) / (source_bytes as f64);
    (ratio > SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE).then_some(ratio)
}

/// Fail-closed ceiling on `alloc_bytes / source_bytes` for synthetic torture shapes (`>= 256 KiB`).
///
/// Catches allocator thrash regressions (e.g. inner-loop `shrink_to` churn producing 29,000x-42,000x
/// allocation ratios) while allowing normal full-pack runs (~1,500x on 300-500 KB files).
#[cfg(test)]
fn check_synth_alloc_thrash(
    label: &str,
    mode: &str,
    source_bytes: u64,
    total_alloc_bytes: u64,
) -> Option<String> {
    let ratio = synth_alloc_thrash_ratio(label, source_bytes, total_alloc_bytes)?;
    let mut msg = String::with_capacity(160);
    write!(
        &mut msg,
        "ALLOC_THRASH: {label} ({mode}) {ratio:.1}x alloc_bytes/source_bytes > ceiling {SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE:.1}x (alloc_bytes={total_alloc_bytes}, source_bytes={source_bytes})"
    ).unwrap_or(());
    Some(msg)
}

/// Entry point for `e2e-shootout torture`.
pub(crate) fn run_torture_suite(args: &[String]) -> Result<(), String> {
    let cli = parse_torture_cli(args)?;
    let binary = env::current_exe().map_err(|err| {
        let mut msg = String::with_capacity(96);
        write!(&mut msg, "failed to locate current_exe: {err}").unwrap_or(());
        msg
    })?;
    let tmp_dir = tempfile::tempdir().map_err(|err| {
        let mut msg = String::with_capacity(96);
        write!(&mut msg, "failed to create tempdir: {err}").unwrap_or(());
        msg
    })?;
    let tmp_root = Path::new(tmp_dir.path());
    let synth_dir = tmp_root.join("synthetic");
    generate_synthetic_torture_fixtures(&synth_dir, cli.scale)?;

    let timeout = Duration::from_secs(cli.timeout_secs);
    let mut runner = SingleFileRunner::new(binary.clone(), cli.timeout_secs, cli.skip_real);

    println!(
        "| Torture Case | Mode | Size (MB) | Eval | Run (ms) | MB/s | Parse | Proj | Sem | Screen | Match | Eval/Pub | Other | Allocs | Alloc (KB) | RSS (MB) | RSS/MB | Hits |"
    );
    println!(
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    );

    let mut case_idx = 0_usize;
    let corpora_root: &Path = cli.corpora.as_path();
    let mut run_err = None;
    if !cli.skip_real {
        for c in &REAL_CASES {
            let repo: PathBuf = corpora_root.join(c.repo_sub);
            if let Err(err) =
                runner.run_case(case_idx, c.label, c.mode, &repo, c.rel_file, tmp_root)
            {
                run_err = Some(err);
                break;
            }
            case_idx += 1;
        }
    }
    if let Some(err) = run_err {
        return Err(format_single_run_error(&runner.binary, err));
    }
    for c in &SYNTH_CASES {
        if let Err(err) =
            runner.run_case(case_idx, c.label, c.mode, &synth_dir, c.rel_file, tmp_root)
        {
            run_err = Some(err);
            break;
        }
        case_idx += 1;
    }
    if let Some(err) = run_err {
        return Err(format_single_run_error(&runner.binary, err));
    }

    // Part 2: Empirical N vs 4N Linearity Gate
    if !cli.skip_linearity {
        println!();
        println!("### Part 2: Empirical N vs 4N Linearity Gate");
        println!();
        println!("| Shape | Mode | N -> 4N | t(N) ms | t(4N) ms | Ratio (4N/N) | Status |");
        println!("|---|---|---|---:|---:|---:|---|");

        let mut rel_buf = String::with_capacity(64);
        let mut list_name_buf = String::with_capacity(64);

        for spec in &LINEARITY_SPECS {
            let n_small = scaled(spec.n_small, cli.scale);
            let n_large = scaled(spec.n_large, cli.scale);

            rel_buf.clear();
            write!(&mut rel_buf, "linearity/{}_1x.{}", spec.shape, spec.ext).unwrap_or(());
            list_name_buf.clear();
            write!(&mut list_name_buf, "lin_{}_1x.list", spec.shape).unwrap_or(());
            let list_1x: PathBuf = tmp_root.join(&list_name_buf);
            let r1 = match runner.run_single(
                spec.mode,
                &synth_dir,
                &rel_buf,
                &list_1x,
                spec.expected_references(n_small),
            ) {
                Ok(out) => out,
                Err(err) => {
                    run_err = Some(err);
                    break;
                }
            };

            rel_buf.clear();
            write!(&mut rel_buf, "linearity/{}_4x.{}", spec.shape, spec.ext).unwrap_or(());
            list_name_buf.clear();
            write!(&mut list_name_buf, "lin_{}_4x.list", spec.shape).unwrap_or(());
            let list_4x: PathBuf = tmp_root.join(&list_name_buf);
            let r4 = match runner.run_single(
                spec.mode,
                &synth_dir,
                &rel_buf,
                &list_4x,
                spec.expected_references(n_large),
            ) {
                Ok(out) => out,
                Err(err) => {
                    run_err = Some(err);
                    break;
                }
            };

            match (r1, r4) {
                (SingleFileOutcome::Metrics(m1), SingleFileOutcome::Metrics(m4)) => {
                    let t1 = m1.run_ms();
                    let t4 = m4.run_ms();
                    let ratio = if t1 > 0.0 { t4 / t1 } else { 0.0 };
                    let non_linear = t4 >= LINEARITY_MIN_MS && ratio > LINEARITY_MAX_RATIO;
                    let invalid_1x = m1.rules_loaded == 0
                        || m1.tally_evaluated == 0
                        || m1.tally_refused_files > 0;
                    let invalid_4x = m4.rules_loaded == 0
                        || m4.tally_evaluated == 0
                        || m4.tally_refused_files > 0;
                    let status = if invalid_1x || invalid_4x {
                        "**ERR**"
                    } else if non_linear {
                        "**NON-LINEAR**"
                    } else {
                        "OK"
                    };
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {t1:.1} | {t4:.1} | {ratio:.2}x | {status} |",
                        spec.shape, spec.mode
                    );
                    if invalid_1x {
                        runner.flags.push(SuiteFlag::LinearityInvalid {
                            shape: spec.shape,
                            mode: spec.mode,
                            scale_tag: "1x",
                            rules: m1.rules_loaded,
                            eval: m1.tally_evaluated,
                            refused: m1.tally_refused_files,
                        });
                    }
                    if invalid_4x {
                        runner.flags.push(SuiteFlag::LinearityInvalid {
                            shape: spec.shape,
                            mode: spec.mode,
                            scale_tag: "4x",
                            rules: m4.rules_loaded,
                            eval: m4.tally_evaluated,
                            refused: m4.tally_refused_files,
                        });
                    }
                    if non_linear {
                        runner.flags.push(SuiteFlag::NonLinear {
                            shape: spec.shape,
                            mode: spec.mode,
                            n_small,
                            t1,
                            n_large,
                            t4,
                            ratio,
                        });
                    }
                }
                (res1, res4) => {
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {res1} | {res4} | — | **ERR** |",
                        spec.shape, spec.mode
                    );
                    runner.flags.push(SuiteFlag::LinearityFailed {
                        shape: spec.shape,
                        mode: spec.mode,
                        r1: res1,
                        r4: res4,
                    });
                }
            }
        }
        if let Some(err) = run_err {
            return Err(format_single_run_error(&runner.binary, err));
        }
    }

    let mut gate_flags: Vec<String> = runner.flags.iter().map(ToString::to_string).collect();

    // Part 3 (optional): Synthetic Engine-Edge Stress Gate
    if cli.with_edge_gate {
        println!();
        let edge_flags = edge_gate::run_edge_gate_on_dir(
            &binary,
            &synth_dir,
            tmp_root,
            cli.scale,
            cli.timeout_secs,
        )?;
        gate_flags.extend(edge_flags);
    }

    // Part 4: Multi-Worker Parallel Speedup & Peak RSS Ratio Gate
    println!();
    run_parallel_scaling_gate(&binary, tmp_root, cli.scale, timeout, &mut gate_flags)?;

    // Part 5: High-Hit Cold + Warm Cache Force-Multiplier Gate
    println!();
    run_high_hit_warm_cache_gate(&binary, tmp_root, cli.scale, timeout, &mut gate_flags)?;

    println!();
    println!("### Gate Summary");
    if gate_flags.is_empty() {
        println!(
            "- All gates OK (no NON-LINEAR, LOW_MBPS, HIGH_RSS, PARALLEL, WARM_CACHE, or TIMEOUT/ERR flags)."
        );
        Ok(())
    } else {
        for flag in &gate_flags {
            println!("- {flag}");
        }
        if cli.enforce {
            let mut msg = String::with_capacity(64);
            write!(
                &mut msg,
                "Torture gate enforcement failed ({} violation(s)).",
                gate_flags.len()
            )
            .unwrap_or(());
            Err(msg)
        } else {
            Ok(())
        }
    }
}
