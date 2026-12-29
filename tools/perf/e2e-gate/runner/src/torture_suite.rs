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

/// Spawn `binary` with `args`, drain stdout/stderr concurrently, and kill it if `timeout` elapses.
pub(crate) fn run_child_with_timeout(
    binary: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<ChildOutcome, String> {
    let mut child = Command::new(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("failed to spawn {}: {err}", binary.display()))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| String::from("missing piped child stdout"))?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| String::from("missing piped child stderr"))?;

    let stdout_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let stderr_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("wait failed for {}: {err}", binary.display()));
            }
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();

    match status {
        Some(st) => Ok(ChildOutcome::Finished {
            rc: st.code().unwrap_or(1),
            stdout,
            stderr,
        }),
        None => Ok(ChildOutcome::TimedOut),
    }
}

/// Extract the final JSON summary object line from child stdout.
pub(crate) fn parse_child_metrics(stdout: &str) -> Result<TortureChildMetrics, String> {
    let line = stdout
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('{'))
        .ok_or_else(|| String::from("no_json"))?;
    let metrics = serde_json::from_str::<TortureChildMetrics>(line.trim())
        .map_err(|err| format!("bad_json:{err}"))?;
    if !metrics.wall_ms.is_finite()
        || metrics.wall_ms < 0.0
        || !metrics.proc_wall_s.is_finite()
        || metrics.proc_wall_s < 0.0
        || !metrics.peak_rss_mb.is_finite()
        || metrics.peak_rss_mb < 0.0
    {
        return Err(String::from("bad_json:non_finite_or_negative_metrics"));
    }
    Ok(metrics)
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

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let next = |idx: &mut usize| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg {
            "--enforce" => cli.enforce = true,
            "--skip-linearity" => cli.skip_linearity = true,
            "--skip-real" => cli.skip_real = true,
            "--with-edge-gate" => cli.with_edge_gate = true,
            "--no-edge-gate" | "--skip-edge-gate" => cli.with_edge_gate = false,
            "--corpora" => cli.corpora = PathBuf::from(next(&mut i)?),
            "--scale" => {
                let raw = next(&mut i)?;
                cli.scale = raw
                    .parse::<f64>()
                    .map_err(|err| format!("invalid --scale {raw}: {err}"))?;
                if !cli.scale.is_finite() || cli.scale <= 0.0 {
                    return Err(format!("--scale must be positive (got {raw})"));
                }
            }
            "--timeout" => {
                let raw = next(&mut i)?;
                cli.timeout_secs = raw
                    .parse::<u64>()
                    .map_err(|err| format!("invalid --timeout {raw}: {err}"))?;
                if cli.timeout_secs == 0 {
                    return Err(String::from("--timeout must be >= 1"));
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: e2e-shootout torture [--enforce] [--skip-linearity] [--skip-real] [--with-edge-gate] [--corpora <dir>] [--scale <f64>] [--timeout <secs>]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown torture argument: {other}")),
        }
        i += 1;
    }
    Ok(cli)
}

fn run_single_file_case(
    binary: &Path,
    mode: &str,
    repo_root: &Path,
    rel_file: &str,
    list_file: &Path,
    timeout: Duration,
    expected_references: Option<(&fixtures::LinearitySpec, usize)>,
) -> Result<Result<TortureChildMetrics, String>, String> {
    fs::write(list_file, format!("{rel_file}\n"))
        .map_err(|err| format!("failed to write {}: {err}", list_file.display()))?;
    let mut args = vec![
        String::from("--mode"),
        mode.to_owned(),
        String::from("--repo-root"),
        repo_root.display().to_string(),
        String::from("--files-list"),
        list_file.display().to_string(),
        String::from("--workers"),
        String::from("1"),
        String::from("--profile-stages"),
    ];
    let dump = list_file.with_extension("jsonl");
    if expected_references.is_some() {
        args.push(String::from("--dump-jsonl"));
        args.push(dump.display().to_string());
    }
    match run_child_with_timeout(binary, &args, timeout)? {
        ChildOutcome::TimedOut => Ok(Err(String::from("TIMEOUT"))),
        ChildOutcome::Finished { rc, stdout, .. } => {
            if rc != 0 {
                return Ok(Err(format!("ERR:{rc}")));
            }
            if let Some((spec, n)) = expected_references {
                let input = (spec.generator)(n);
                let output = fs::File::open(dump).map_err(|e| e.to_string())?;
                if let Err(error) = fixtures::verify_references(
                    &input,
                    std::io::BufReader::new(output),
                    spec.references,
                    n,
                ) {
                    return Ok(Err(error));
                }
            }
            match parse_child_metrics(&stdout) {
                Ok(metrics) => Ok(Ok(metrics)),
                Err(err) => Ok(Err(format!("ERR:{err}"))),
            }
        }
    }
}

/// Fail-closed ceiling on `alloc_bytes / source_bytes` for synthetic torture shapes (`>= 256 KiB`).
///
/// Catches allocator thrash regressions (e.g. inner-loop `shrink_to` churn producing 29,000x-42,000x
/// allocation ratios) while allowing normal full-pack runs (~1,500x on 300-500 KB files).
fn check_synth_alloc_thrash(
    label: &str,
    mode: &str,
    source_bytes: u64,
    total_alloc_bytes: u64,
) -> Option<String> {
    if !label.starts_with("synth/") || source_bytes < SYNTH_ALLOC_MIN_BYTES {
        return None;
    }
    let ratio = (total_alloc_bytes as f64) / (source_bytes as f64);
    if ratio > SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE {
        return Some(format!(
            "ALLOC_THRASH: {label} ({mode}) {ratio:.1}x alloc_bytes/source_bytes > ceiling {SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE:.1}x (alloc_bytes={total_alloc_bytes}, source_bytes={source_bytes})"
        ));
    }
    None
}

/// Entry point for `e2e-shootout torture`.
pub(crate) fn run_torture_suite(args: &[String]) -> Result<(), String> {
    let cli = parse_torture_cli(args)?;
    let binary =
        env::current_exe().map_err(|err| format!("failed to locate current_exe: {err}"))?;
    let tmp_dir = tempfile::tempdir().map_err(|err| format!("failed to create tempdir: {err}"))?;
    let synth_dir = tmp_dir.path().join("synthetic");
    generate_synthetic_torture_fixtures(&synth_dir, cli.scale)?;

    let timeout = Duration::from_secs(cli.timeout_secs);
    let mut gate_flags: Vec<String> = Vec::new();

    // Each pack runs separately, including packs that share a generated file.
    let mut cases: Vec<(&'static str, &'static str, PathBuf, &'static str)> = Vec::new();
    if !cli.skip_real {
        for c in &REAL_CASES {
            cases.push((c.label, c.mode, cli.corpora.join(c.repo_sub), c.rel_file));
        }
    }
    for c in &SYNTH_CASES {
        cases.push((c.label, c.mode, synth_dir.clone(), c.rel_file));
    }

    println!(
        "| Torture Case | Mode | Size (MB) | Eval | Run (ms) | MB/s | Parse | Proj | Sem | Screen | Match | Eval/Pub | Other | Allocs | Alloc (KB) | RSS (MB) | RSS/MB | Hits |"
    );
    println!(
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    );

    for (idx, (label, mode, repo, rel)) in cases.iter().enumerate() {
        let full = repo.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            println!(
                "| {label} | {mode} | — | — | **MISSING** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
            );
            if !cli.skip_real || !label.starts_with("real/") {
                gate_flags.push(format!(
                    "MISSING_CORPUS: {label} ({mode}) not found at {}",
                    full.display()
                ));
            }
            continue;
        };
        let sz_mb = meta.len() as f64 / 1_048_576.0;
        let list_file = tmp_dir.path().join(format!("case_{idx}.list"));

        match run_single_file_case(&binary, mode, repo, rel, &list_file, timeout, None)? {
            Err(tag) if tag == "TIMEOUT" => {
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **TIMEOUT >{}s** | — | — | — | — | — | — | — | — | — | — | — | — | — |",
                    cli.timeout_secs
                );
                gate_flags.push(format!(
                    "TIMEOUT: {label} ({mode}) exceeded {}s",
                    cli.timeout_secs
                ));
            }
            Err(tag) => {
                let code = tag.strip_prefix("ERR:").unwrap_or(&tag);
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **ERR rc={code}** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
                );
                gate_flags.push(format!("ERR: {label} ({mode}) exited rc={code}"));
            }
            Ok(m) => {
                let run_ms = m.run_ms();
                let other_ms = m.other_ms();
                let mbps = if run_ms > 0.0 {
                    sz_mb / (run_ms / 1000.0)
                } else {
                    0.0
                };
                let rss = m.peak_rss_mb;
                let rss_per_mb = rss / sz_mb.max(0.5);
                let synth_slow_warn = label.starts_with("synth/")
                    && !label.contains("synerr")
                    && sz_mb >= SYNTH_MIN_MB
                    && mbps < SYNTH_WARN_MBPS;
                let mbps_cell = if synth_slow_warn {
                    format!("{mbps:.1} [WARN]")
                } else {
                    format!("{mbps:.1}")
                };
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | {} | {run_ms:.1} | {mbps_cell} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {other_ms:.1} | {} | {:.1} | {rss:.1} | {rss_per_mb:.1}x | {} |",
                    m.tally_evaluated,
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
                    gate_flags.push(format!("ZERO_RULES: {label} ({mode}) loaded 0 rules"));
                }
                if !label.contains("synerr") {
                    if m.tally_evaluated == 0 {
                        gate_flags.push(format!("ZERO_EVAL: {label} ({mode}) evaluated 0 files"));
                    }
                    if m.tally_refused_files > 0 {
                        gate_flags.push(format!(
                            "REFUSED: {label} ({mode}) refused {} file(s): {:?}",
                            m.tally_refused_files, m.refused_error
                        ));
                    }
                }
                if label.starts_with("real/") && sz_mb >= 1.0 && mbps < REAL_MIN_MBPS {
                    gate_flags.push(format!(
                        "LOW_MBPS: {label} ({mode}) {mbps:.2} MB/s < {REAL_MIN_MBPS:.1} MB/s (size={sz_mb:.2} MB, run={run_ms:.1} ms)"
                    ));
                }
                if label.starts_with("synth/")
                    && !label.contains("synerr")
                    && sz_mb >= SYNTH_MIN_MB
                    && mbps < SYNTH_MIN_MBPS
                {
                    gate_flags.push(format!(
                        "LOW_SYNTH_MBPS: {label} ({mode}) {mbps:.2} MB/s < {SYNTH_MIN_MBPS:.2} MB/s (size={sz_mb:.2} MB, run={run_ms:.1} ms)"
                    ));
                }
                if label.starts_with("synth/")
                    && sz_mb < SMALL_FILE_MAX_MB
                    && rss > SMALL_FILE_MAX_RSS_MB
                {
                    gate_flags.push(format!(
                        "HIGH_SMALL_RSS: {label} ({mode}) {rss:.1} MB > {SMALL_FILE_MAX_RSS_MB:.1} MB (size={sz_mb:.2} MB)"
                    ));
                }
                if sz_mb >= LARGE_FILE_MIN_MB && (rss / sz_mb) > LARGE_FILE_MAX_RSS_RATIO {
                    gate_flags.push(format!(
                        "HIGH_RSS: {label} ({mode}) {:.1}x > {LARGE_FILE_MAX_RSS_RATIO:.1}x (rss={rss:.1} MB, size={sz_mb:.2} MB)",
                        rss / sz_mb
                    ));
                }
                if let Some(flag) =
                    check_synth_alloc_thrash(label, mode, meta.len(), m.total_alloc_bytes)
                {
                    gate_flags.push(flag);
                }
            }
        }
    }

    // Part 2: Empirical N vs 4N Linearity Gate
    if !cli.skip_linearity {
        println!();
        println!("### Part 2: Empirical N vs 4N Linearity Gate");
        println!();
        println!("| Shape | Mode | N -> 4N | t(N) ms | t(4N) ms | Ratio (4N/N) | Status |");
        println!("|---|---|---|---:|---:|---:|---|");

        for spec in &LINEARITY_SPECS {
            let n_small = scaled(spec.n_small, cli.scale);
            let n_large = scaled(spec.n_large, cli.scale);
            let rel_1x = format!("linearity/{}_1x.{}", spec.shape, spec.ext);
            let rel_4x = format!("linearity/{}_4x.{}", spec.shape, spec.ext);
            let list_1x = tmp_dir.path().join(format!("lin_{}_1x.list", spec.shape));
            let list_4x = tmp_dir.path().join(format!("lin_{}_4x.list", spec.shape));

            let r1 = run_single_file_case(
                &binary,
                spec.mode,
                &synth_dir,
                &rel_1x,
                &list_1x,
                timeout,
                spec.expected_references(n_small),
            )?;
            let r4 = run_single_file_case(
                &binary,
                spec.mode,
                &synth_dir,
                &rel_4x,
                &list_4x,
                timeout,
                spec.expected_references(n_large),
            )?;

            match (r1, r4) {
                (Ok(m1), Ok(m4)) => {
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
                        gate_flags.push(format!(
                            "ERR: linearity/{} ({}) 1x workload invalid (rules={}, eval={}, refused={})",
                            spec.shape,
                            spec.mode,
                            m1.rules_loaded,
                            m1.tally_evaluated,
                            m1.tally_refused_files
                        ));
                    }
                    if invalid_4x {
                        gate_flags.push(format!(
                            "ERR: linearity/{} ({}) 4x workload invalid (rules={}, eval={}, refused={})",
                            spec.shape,
                            spec.mode,
                            m4.rules_loaded,
                            m4.tally_evaluated,
                            m4.tally_refused_files
                        ));
                    }
                    if non_linear {
                        gate_flags.push(format!(
                            "NON-LINEAR: {} ({}) t({n_small})={t1:.1}ms, t({n_large})={t4:.1}ms, ratio={ratio:.2}x > {LINEARITY_MAX_RATIO:.1}x",
                            spec.shape, spec.mode
                        ));
                    }
                }
                (res1, res4) => {
                    let t1_s = match res1 {
                        Ok(_) => String::from("ok"),
                        Err(e) => e,
                    };
                    let t4_s = match res4 {
                        Ok(_) => String::from("ok"),
                        Err(e) => e,
                    };
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {t1_s} | {t4_s} | — | **ERR** |",
                        spec.shape, spec.mode
                    );
                    gate_flags.push(format!(
                        "ERR: linearity/{} ({}) failed (1x={t1_s}, 4x={t4_s})",
                        spec.shape, spec.mode
                    ));
                }
            }
        }
    }

    // Part 3 (optional): Synthetic Engine-Edge Stress Gate
    if cli.with_edge_gate {
        println!();
        let edge_flags = edge_gate::run_edge_gate_on_dir(
            &binary,
            &synth_dir,
            tmp_dir.path(),
            cli.scale,
            cli.timeout_secs,
        )?;
        gate_flags.extend(edge_flags);
    }

    // Part 4: Multi-Worker Parallel Speedup & Peak RSS Ratio Gate
    println!();
    run_parallel_scaling_gate(&binary, tmp_dir.path(), cli.scale, timeout, &mut gate_flags)?;

    // Part 5: High-Hit Cold + Warm Cache Force-Multiplier Gate
    println!();
    run_high_hit_warm_cache_gate(&binary, tmp_dir.path(), cli.scale, timeout, &mut gate_flags)?;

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
            Err(format!(
                "Torture gate enforcement failed ({} violation(s)).",
                gate_flags.len()
            ))
        } else {
            Ok(())
        }
    }
}
