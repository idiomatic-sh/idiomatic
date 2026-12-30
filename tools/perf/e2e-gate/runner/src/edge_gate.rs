//! Pure-Rust Synthetic Engine-Edge Stress Gate (`e2e-shootout edge-gate`).
//!
//! Replaces `run_engine_edge_gate.sh`: compiles and executes all 3 synthetic engine-edge
//! stress packs (`tools/perf/e2e-gate/engine-edge-pack/{python,json,typescript}`, 25 rules)
//! against deterministic adversarial stress shapes and empirical `(N, 4N)` linearity pairs
//! to catch any `O(N^2)` regression in the Ryo engine itself.

use crate::all_packs::{NoopSdkLoader, NoopSdkSink, canonical_pack_dir};
use crate::gate::locate_repo_root;
use crate::torture_suite::{
    ChildOutcome, TortureChildMetrics, generate_synthetic_torture_fixtures, parse_child_metrics,
    run_child_with_timeout, scaled,
};
use crate::{AllocTrackingGuard, module_paths};
use instrumentation::Off as InstrumentsOff;
use ryo_python::settings::{PythonTargetVersion, Settings as PythonSettings};
use ryo_sdk::query::{
    BatchBytes, BatchCache, BatchPath, CompiledQuery, ExecutionWorkers, FileFindings, MatchHit,
    ProfileRecording, ProviderName, QueryModule, QueryPackSpec, RecordedProfile, RuleSource,
    RunEntryServicePort, RunRequest, ScreeningPolicy, SdkModuleName, SdkModuleSource, SdkRuleName,
    SdkRuleSource, SdkSettings, SourceFile,
};
use sha2::{Digest as _, Sha256};
use std::env;
use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const LINEARITY_MIN_MS: f64 = 50.0;
const LINEARITY_MAX_RATIO: f64 = 6.5;
const RULE_SCALING_MAX_RATIO: f64 = 3.5;
const RETAIN_BUF_CAP: usize = 4096;
const MAX_RULE_FILE_BYTES: u64 = 16 * 1024 * 1024;

struct SmokePack {
    label: &'static str,
    mode: &'static str,
    pack_subdir: &'static str,
    file_name: &'static str,
    content: &'static str,
}

const SMOKE_PACKS: [SmokePack; 3] = [
    SmokePack {
        label: "python",
        mode: "python",
        pack_subdir: "python",
        file_name: "smoke.py",
        content: "x = 1\n",
    },
    SmokePack {
        label: "json",
        mode: "json-vacuum",
        pack_subdir: "json",
        file_name: "smoke.json",
        content: "{\"a\": 1}\n",
    },
    SmokePack {
        label: "typescript",
        mode: "typescript",
        pack_subdir: "typescript",
        file_name: "smoke.ts",
        content: "export function f() { return 1; }\n",
    },
];

struct EdgeStressCase {
    label: &'static str,
    mode: &'static str,
    pack_subdir: &'static str,
    rel_file: &'static str,
}

const STRESS_CASES: [EdgeStressCase; 9] = [
    EdgeStressCase {
        label: "py-wide-15k-tuple-dict",
        mode: "python",
        pack_subdir: "python",
        rel_file: "python/wide_15k_tuple_dict.py",
    },
    EdgeStressCase {
        label: "py-wide-20k-dict",
        mode: "python",
        pack_subdir: "python",
        rel_file: "python/wide_20k_dict.py",
    },
    EdgeStressCase {
        label: "py-miss-30k-calls",
        mode: "python",
        pack_subdir: "python",
        rel_file: "python/near_miss_30k_calls.py",
    },
    EdgeStressCase {
        label: "py-cfg-500-diam",
        mode: "python",
        pack_subdir: "python",
        rel_file: "python/cfg_500_diamonds.py",
    },
    EdgeStressCase {
        label: "py-hits-15k",
        mode: "python",
        pack_subdir: "python",
        rel_file: "python/hit_storm_15k_unused.py",
    },
    EdgeStressCase {
        label: "py-noqa-10k",
        mode: "python",
        pack_subdir: "python",
        rel_file: "python/noqa_storm_10k.py",
    },
    EdgeStressCase {
        label: "json-wide-50k",
        mode: "json-vacuum",
        pack_subdir: "json",
        rel_file: "json/wide_50k_members.json",
    },
    EdgeStressCase {
        label: "json-deep-100",
        mode: "json-vacuum",
        pack_subdir: "json",
        rel_file: "json/deep_100_nest.json",
    },
    EdgeStressCase {
        label: "ts-cfg-500-diam",
        mode: "typescript",
        pack_subdir: "typescript",
        rel_file: "ts/cfg_500_diamonds.ts",
    },
];

struct EdgeLinearityCase {
    shape: &'static str,
    mode: &'static str,
    pack_subdir: &'static str,
    rel_1x: &'static str,
    rel_4x: &'static str,
    n_small: usize,
    n_large: usize,
}

const LINEARITY_CASES: [EdgeLinearityCase; 4] = [
    EdgeLinearityCase {
        shape: "py_tuple_dict",
        mode: "python",
        pack_subdir: "python",
        rel_1x: "linearity/py_tuple_dict_1x.py",
        rel_4x: "linearity/py_tuple_dict_4x.py",
        n_small: 2000,
        n_large: 8000,
    },
    EdgeLinearityCase {
        shape: "py_wide_dict",
        mode: "python",
        pack_subdir: "python",
        rel_1x: "linearity/py_wide_dict_1x.py",
        rel_4x: "linearity/py_wide_dict_4x.py",
        n_small: 2500,
        n_large: 10000,
    },
    EdgeLinearityCase {
        shape: "json_wide_members",
        mode: "json-vacuum",
        pack_subdir: "json",
        rel_1x: "linearity/json_wide_members_1x.json",
        rel_4x: "linearity/json_wide_members_4x.json",
        n_small: 5000,
        n_large: 20000,
    },
    EdgeLinearityCase {
        shape: "ts_wide_obj",
        mode: "typescript",
        pack_subdir: "typescript",
        rel_1x: "linearity/ts_wide_obj_1x.ts",
        rel_4x: "linearity/ts_wide_obj_4x.ts",
        n_small: 3000,
        n_large: 12000,
    },
];

struct EdgeGateCli {
    enforce: bool,
    scale: f64,
    timeout_secs: u64,
}

fn parse_edge_gate_cli(args: &[String]) -> Result<EdgeGateCli, String> {
    let mut cli = EdgeGateCli {
        enforce: false,
        scale: 1.0,
        timeout_secs: DEFAULT_TIMEOUT_SECS,
    };
    let mut err_buf = String::with_capacity(64);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--enforce" => cli.enforce = true,
            "--scale" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    err_buf.clear();
                    write!(&mut err_buf, "missing value for {arg}").unwrap_or(());
                    return Err(err_buf);
                };
                cli.scale = match raw.parse::<f64>() {
                    Ok(v) => v,
                    Err(err) => {
                        err_buf.clear();
                        write!(&mut err_buf, "invalid --scale {raw}: {err}").unwrap_or(());
                        return Err(err_buf);
                    }
                };
                if !cli.scale.is_finite() || cli.scale <= 0.0 {
                    err_buf.clear();
                    write!(&mut err_buf, "--scale must be positive (got {raw})").unwrap_or(());
                    return Err(err_buf);
                }
            }
            "--timeout" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    err_buf.clear();
                    write!(&mut err_buf, "missing value for {arg}").unwrap_or(());
                    return Err(err_buf);
                };
                cli.timeout_secs = match raw.parse::<u64>() {
                    Ok(v) => v,
                    Err(err) => {
                        err_buf.clear();
                        write!(&mut err_buf, "invalid --timeout {raw}: {err}").unwrap_or(());
                        return Err(err_buf);
                    }
                };
                if cli.timeout_secs == 0 {
                    err_buf.clear();
                    err_buf.push_str("--timeout must be >= 1");
                    return Err(err_buf);
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: e2e-shootout edge-gate [--enforce] [--scale <f64>] [--timeout <secs>]"
                );
                std::process::exit(0);
            }
            other => {
                err_buf.clear();
                write!(&mut err_buf, "unknown edge-gate argument: {other}").unwrap_or(());
                return Err(err_buf);
            }
        }
        i += 1;
    }
    Ok(cli)
}

enum PackCaseOutcome {
    Ok(TortureChildMetrics),
    TimedOut,
    ExitCode(i32),
    ParseErr(String),
}

struct ChildPackRunner<'a> {
    binary: &'a Path,
    timeout: Duration,
    smoke_args: Vec<String>,
    case_args: Vec<String>,
    list_content: String,
    detail_buf: String,
    msg_buf: String,
    gate_flags: Vec<String>,
}

impl<'a> ChildPackRunner<'a> {
    fn new(binary: &'a Path, timeout: Duration) -> Self {
        Self {
            binary,
            timeout,
            smoke_args: vec![
                String::from("--mode"),
                String::with_capacity(32),
                String::from("--pack-dir"),
                String::with_capacity(128),
                String::from("--repo-root"),
                String::with_capacity(128),
                String::from("--files-list"),
                String::with_capacity(128),
                String::from("--workers"),
                String::from("1"),
            ],
            case_args: vec![
                String::from("--mode"),
                String::with_capacity(32),
                String::from("--pack-dir"),
                String::with_capacity(128),
                String::from("--repo-root"),
                String::with_capacity(128),
                String::from("--files-list"),
                String::with_capacity(128),
                String::from("--workers"),
                String::from("1"),
                String::from("--profile-stages"),
            ],
            list_content: String::with_capacity(64),
            detail_buf: String::with_capacity(256),
            msg_buf: String::with_capacity(256),
            gate_flags: Vec::with_capacity(16),
        }
    }

    fn run_pack_case(
        &mut self,
        mode: &str,
        pack_dir: &Path,
        repo_root: &Path,
        rel_file: &str,
        list_file: &Path,
    ) -> Result<PackCaseOutcome, String> {
        self.list_content.clear();
        if self.list_content.capacity() > RETAIN_BUF_CAP {
            self.list_content.shrink_to(RETAIN_BUF_CAP);
        }
        writeln!(&mut self.list_content, "{rel_file}").unwrap_or(());
        if let Err(err) = fs::write(list_file, &self.list_content) {
            self.msg_buf.clear();
            if self.msg_buf.capacity() > RETAIN_BUF_CAP {
                self.msg_buf.shrink_to(RETAIN_BUF_CAP);
            }
            write!(
                &mut self.msg_buf,
                "failed to write {}: {err}",
                list_file.display()
            )
            .unwrap_or(());
            return Err(std::mem::take(&mut self.msg_buf));
        }

        self.case_args[1].clear();
        self.case_args[1].push_str(mode);
        self.case_args[3].clear();
        write!(&mut self.case_args[3], "{}", pack_dir.display()).unwrap_or(());
        self.case_args[5].clear();
        write!(&mut self.case_args[5], "{}", repo_root.display()).unwrap_or(());
        self.case_args[7].clear();
        write!(&mut self.case_args[7], "{}", list_file.display()).unwrap_or(());

        match run_child_with_timeout(self.binary, &self.case_args, self.timeout)? {
            ChildOutcome::TimedOut => Ok(PackCaseOutcome::TimedOut),
            ChildOutcome::Finished { rc, stdout, .. } => {
                if rc != 0 {
                    return Ok(PackCaseOutcome::ExitCode(rc));
                }
                match parse_child_metrics(&stdout) {
                    Ok(m) => Ok(PackCaseOutcome::Ok(m)),
                    Err(err) => Ok(PackCaseOutcome::ParseErr(err)),
                }
            }
        }
    }

    fn verify_pack_compile(
        &mut self,
        smoke: &SmokePack,
        pack_dir: &Path,
        smoke_dir: &Path,
        list_file: &Path,
    ) -> Result<(), String> {
        self.list_content.clear();
        if self.list_content.capacity() > RETAIN_BUF_CAP {
            self.list_content.shrink_to(RETAIN_BUF_CAP);
        }
        writeln!(&mut self.list_content, "{}", smoke.file_name).unwrap_or(());
        if let Err(err) = fs::write(list_file, &self.list_content) {
            self.msg_buf.clear();
            if self.msg_buf.capacity() > RETAIN_BUF_CAP {
                self.msg_buf.shrink_to(RETAIN_BUF_CAP);
            }
            write!(
                &mut self.msg_buf,
                "failed to write {}: {err}",
                list_file.display()
            )
            .unwrap_or(());
            return Err(std::mem::take(&mut self.msg_buf));
        }

        self.smoke_args[1].clear();
        self.smoke_args[1].push_str(smoke.mode);
        self.smoke_args[3].clear();
        write!(&mut self.smoke_args[3], "{}", pack_dir.display()).unwrap_or(());
        self.smoke_args[5].clear();
        write!(&mut self.smoke_args[5], "{}", smoke_dir.display()).unwrap_or(());
        self.smoke_args[7].clear();
        write!(&mut self.smoke_args[7], "{}", list_file.display()).unwrap_or(());

        match run_child_with_timeout(self.binary, &self.smoke_args, self.timeout)? {
            ChildOutcome::TimedOut => {
                self.msg_buf.clear();
                if self.msg_buf.capacity() > RETAIN_BUF_CAP {
                    self.msg_buf.shrink_to(RETAIN_BUF_CAP);
                }
                write!(
                    &mut self.msg_buf,
                    "COMPILE_ERR: {} ({}, {}) timed out after {}s",
                    smoke.label,
                    smoke.mode,
                    pack_dir.display(),
                    self.timeout.as_secs()
                )
                .unwrap_or(());
                eprintln!("ERROR: {}", self.msg_buf);
                self.gate_flags.push(std::mem::take(&mut self.msg_buf));
            }
            ChildOutcome::Finished { rc, stderr, .. } if rc != 0 => {
                self.detail_buf.clear();
                if self.detail_buf.capacity() > RETAIN_BUF_CAP {
                    self.detail_buf.shrink_to(RETAIN_BUF_CAP);
                }
                self.detail_buf.extend(
                    stderr
                        .chars()
                        .take(240)
                        .map(|ch| if ch == '\n' { ' ' } else { ch }),
                );
                let detail = self.detail_buf.trim();
                self.msg_buf.clear();
                if self.msg_buf.capacity() > RETAIN_BUF_CAP {
                    self.msg_buf.shrink_to(RETAIN_BUF_CAP);
                }
                write!(
                    &mut self.msg_buf,
                    "COMPILE_ERR: {} ({}, {}) rc={rc}: {detail}",
                    smoke.label,
                    smoke.mode,
                    pack_dir.display()
                )
                .unwrap_or(());
                eprintln!(
                    "ERROR: Engine-edge pack '{}' failed to compile/run (rc={rc}): {detail}",
                    smoke.label
                );
                self.gate_flags.push(std::mem::take(&mut self.msg_buf));
            }
            ChildOutcome::Finished { .. } => {}
        }
        Ok(())
    }

    fn into_flags(self) -> Vec<String> {
        self.gate_flags
    }
}

/// Run the full Engine-Edge Stress Gate (Phase 0 smoke compile + Part 1 stress shapes +
/// Part 2 empirical `(N, 4N)` linearity) against pre-generated synthetic fixtures in `synth_dir`.
/// Returns all collected gate failure flags.
pub(crate) fn run_edge_gate_on_dir(
    binary: &Path,
    synth_dir: &Path,
    tmp_dir: &Path,
    scale: f64,
    timeout_secs: u64,
) -> Result<Vec<String>, String> {
    let repo_root: PathBuf = locate_repo_root()?;
    let pack_root: PathBuf = repo_root.join("tools/perf/e2e-gate/engine-edge-pack");
    if !pack_root.is_dir() {
        let mut msg = String::with_capacity(96);
        write!(
            &mut msg,
            "engine-edge-pack directory not found: {}",
            pack_root.display()
        )
        .unwrap_or(());
        return Err(msg);
    }

    let timeout = Duration::from_secs(timeout_secs);
    let mut runner = ChildPackRunner::new(binary, timeout);
    let mut name_buf = String::with_capacity(64);
    let mut err_buf = String::with_capacity(256);
    let mut s1_buf = String::with_capacity(64);
    let mut s4_buf = String::with_capacity(64);
    let mut pack_dir = PathBuf::with_capacity(128);
    let mut smoke_file = PathBuf::with_capacity(128);

    // Phase 0: Verify every engine-edge pack compiles & runs cleanly on a tiny smoke file.
    let smoke_dir: PathBuf = tmp_dir.join("edge_smoke");
    if let Err(err) = fs::create_dir_all(&smoke_dir) {
        err_buf.clear();
        write!(
            &mut err_buf,
            "failed to create {}: {err}",
            smoke_dir.display()
        )
        .unwrap_or(());
        return Err(err_buf);
    }
    for smoke in &SMOKE_PACKS {
        smoke_file.clear();
        smoke_file.push(&smoke_dir);
        smoke_file.push(smoke.file_name);
        if let Err(err) = fs::write(&smoke_file, smoke.content) {
            err_buf.clear();
            write!(
                &mut err_buf,
                "failed to write smoke file {}: {err}",
                smoke.file_name
            )
            .unwrap_or(());
            return Err(err_buf);
        }
        pack_dir.clear();
        pack_dir.push(&pack_root);
        pack_dir.push(smoke.pack_subdir);
        name_buf.clear();
        write!(&mut name_buf, "smoke_{}.list", smoke.label).unwrap_or(());
        let list_file = tmp_dir.join(&name_buf);
        runner.verify_pack_compile(smoke, &pack_dir, &smoke_dir, &list_file)?;
    }

    println!("## Engine-Edge Stress Gate");
    println!();
    println!("### Part 1: Adversarial Single-File Stress Shapes");
    println!();
    println!(
        "| Shape | Mode | Size (MB) | Rules | Run (ms) | MB/s | Allocs | Alloc (KB) | RSS (MB) | RSS/MB | Hits | Status |"
    );
    println!("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|");

    for (idx, case) in STRESS_CASES.iter().enumerate() {
        pack_dir.clear();
        pack_dir.push(&pack_root);
        pack_dir.push(case.pack_subdir);
        let full = synth_dir.join(case.rel_file);
        let size_bytes = match fs::metadata(&full) {
            Ok(meta) => meta.len(),
            Err(err) => {
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "missing synthetic fixture {}: {err}",
                    full.display()
                )
                .unwrap_or(());
                return Err(err_buf);
            }
        };
        let sz_mb = size_bytes as f64 / 1_048_576.0;
        name_buf.clear();
        write!(&mut name_buf, "edge_stress_{idx}.list").unwrap_or(());
        let list_file = tmp_dir.join(&name_buf);

        match runner.run_pack_case(case.mode, &pack_dir, synth_dir, case.rel_file, &list_file)? {
            PackCaseOutcome::TimedOut => {
                println!(
                    "| {} | {} | {sz_mb:.2} | — | **TIMEOUT >{timeout_secs}s** | — | — | — | — | — | — | **TIMEOUT** |",
                    case.label, case.mode
                );
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "TIMEOUT: stress/{} ({}) exceeded {timeout_secs}s",
                    case.label, case.mode
                )
                .unwrap_or(());
                runner.gate_flags.push(std::mem::take(&mut err_buf));
            }
            PackCaseOutcome::ExitCode(rc) => {
                println!(
                    "| {} | {} | {sz_mb:.2} | — | **ERR:{rc}** | — | — | — | — | — | — | **ERR** |",
                    case.label, case.mode
                );
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "ERR: stress/{} ({}) failed (ERR:{rc})",
                    case.label, case.mode
                )
                .unwrap_or(());
                runner.gate_flags.push(std::mem::take(&mut err_buf));
            }
            PackCaseOutcome::ParseErr(err) => {
                println!(
                    "| {} | {} | {sz_mb:.2} | — | **ERR:{err}** | — | — | — | — | — | — | **ERR** |",
                    case.label, case.mode
                );
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "ERR: stress/{} ({}) failed (ERR:{err})",
                    case.label, case.mode
                )
                .unwrap_or(());
                runner.gate_flags.push(std::mem::take(&mut err_buf));
            }
            PackCaseOutcome::Ok(m) => {
                let run_ms = m.run_ms();
                let mbps = if run_ms > 0.0 {
                    sz_mb / (run_ms / 1000.0)
                } else {
                    0.0
                };
                let rss = m.peak_rss_mb;
                let rss_per_mb = rss / sz_mb.max(0.5);
                let status = if m.tally_refused_files > 0 {
                    "**REFUSED**"
                } else if m.rules_loaded == 0 || m.tally_evaluated == 0 {
                    "**ERR**"
                } else {
                    "OK"
                };
                println!(
                    "| {} | {} | {sz_mb:.2} | {} | {run_ms:.1} | {mbps:.1} | {} | {:.1} | {rss:.1} | {rss_per_mb:.1}x | {} | {status} |",
                    case.label,
                    case.mode,
                    m.rules_loaded,
                    m.total_alloc_count,
                    m.alloc_kb(),
                    m.canonical_dedup_findings
                );
                if m.rules_loaded == 0 {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "ERR: stress/{} ({}) loaded 0 rules",
                        case.label, case.mode
                    )
                    .unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                }
                if m.tally_evaluated == 0 {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "ERR: stress/{} ({}) evaluated 0 files",
                        case.label, case.mode
                    )
                    .unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                }
                if m.tally_refused_files > 0 {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "ERR: stress/{} ({}) refused {} file(s): {:?}",
                        case.label, case.mode, m.tally_refused_files, m.refused_error
                    )
                    .unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                }
            }
        }
    }

    println!();
    println!("### Part 2: Empirical (N, 4N) Linearity Gate");
    println!();
    println!(
        "| Shape | Mode | N -> 4N | t(N) ms | t(4N) ms | Ratio (4N/N) | MB/s (4N) | Allocs (4N) | Alloc (KB) | RSS (MB) | RSS/MB | Status |"
    );
    println!("|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|");

    for case in &LINEARITY_CASES {
        pack_dir.clear();
        pack_dir.push(&pack_root);
        pack_dir.push(case.pack_subdir);
        let n_small = scaled(case.n_small, scale);
        let n_large = scaled(case.n_large, scale);
        let full_4x = synth_dir.join(case.rel_4x);
        let size_4x = match fs::metadata(&full_4x) {
            Ok(meta) => meta.len(),
            Err(err) => {
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "missing linearity fixture {}: {err}",
                    full_4x.display()
                )
                .unwrap_or(());
                return Err(err_buf);
            }
        };
        let sz4_mb = size_4x as f64 / 1_048_576.0;
        name_buf.clear();
        write!(&mut name_buf, "edge_lin_{}_1x.list", case.shape).unwrap_or(());
        let list_1x = tmp_dir.join(&name_buf);
        name_buf.clear();
        write!(&mut name_buf, "edge_lin_{}_4x.list", case.shape).unwrap_or(());
        let list_4x = tmp_dir.join(&name_buf);

        let res1 = runner.run_pack_case(case.mode, &pack_dir, synth_dir, case.rel_1x, &list_1x)?;
        let res4 = runner.run_pack_case(case.mode, &pack_dir, synth_dir, case.rel_4x, &list_4x)?;

        match (res1, res4) {
            (PackCaseOutcome::Ok(m1), PackCaseOutcome::Ok(m4)) => {
                let t1 = m1.run_ms();
                let t4 = m4.run_ms();
                let ratio = if t1 > 0.0 { t4 / t1 } else { 0.0 };
                let mbps = if t4 > 0.0 {
                    sz4_mb / (t4 / 1000.0)
                } else {
                    0.0
                };
                let rss = m4.peak_rss_mb;
                let rss_per_mb = rss / sz4_mb.max(0.5);
                let invalid_1x =
                    m1.rules_loaded == 0 || m1.tally_evaluated == 0 || m1.tally_refused_files > 0;
                let invalid_4x =
                    m4.rules_loaded == 0 || m4.tally_evaluated == 0 || m4.tally_refused_files > 0;
                let non_linear = t4 >= LINEARITY_MIN_MS && ratio > LINEARITY_MAX_RATIO;
                let status = if invalid_1x || invalid_4x {
                    "**ERR**"
                } else if non_linear {
                    "**NON-LINEAR**"
                } else {
                    "OK"
                };
                println!(
                    "| {} | {} | {n_small} -> {n_large} | {t1:.1} | {t4:.1} | {ratio:.2}x | {mbps:.1} | {} | {:.1} | {rss:.1} | {rss_per_mb:.1}x | {status} |",
                    case.shape,
                    case.mode,
                    m4.total_alloc_count,
                    m4.alloc_kb()
                );
                if invalid_1x {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "ERR: linearity/{} ({}) 1x workload invalid (rules={}, eval={}, refused={})",
                        case.shape,
                        case.mode,
                        m1.rules_loaded,
                        m1.tally_evaluated,
                        m1.tally_refused_files
                    ).unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                }
                if invalid_4x {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "ERR: linearity/{} ({}) 4x workload invalid (rules={}, eval={}, refused={})",
                        case.shape,
                        case.mode,
                        m4.rules_loaded,
                        m4.tally_evaluated,
                        m4.tally_refused_files
                    ).unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                }
                if non_linear {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "NON-LINEAR: linearity/{} ({}) t({n_small})={t1:.1}ms, t({n_large})={t4:.1}ms, ratio={ratio:.2}x > {LINEARITY_MAX_RATIO:.1}x",
                        case.shape, case.mode
                    ).unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                }
            }
            (r1, r4) => {
                let timed_out = matches!(&r1, PackCaseOutcome::TimedOut)
                    || matches!(&r4, PackCaseOutcome::TimedOut);
                s1_buf.clear();
                match &r1 {
                    PackCaseOutcome::Ok(_) => s1_buf.push_str("ok"),
                    PackCaseOutcome::TimedOut => s1_buf.push_str("**TIMEOUT**"),
                    PackCaseOutcome::ExitCode(rc) => write!(&mut s1_buf, "ERR:{rc}").unwrap_or(()),
                    PackCaseOutcome::ParseErr(e) => write!(&mut s1_buf, "ERR:{e}").unwrap_or(()),
                }
                s4_buf.clear();
                match &r4 {
                    PackCaseOutcome::Ok(_) => s4_buf.push_str("ok"),
                    PackCaseOutcome::TimedOut => {
                        write!(&mut s4_buf, "**TIMEOUT >{timeout_secs}s**").unwrap_or(());
                    }
                    PackCaseOutcome::ExitCode(rc) => write!(&mut s4_buf, "ERR:{rc}").unwrap_or(()),
                    PackCaseOutcome::ParseErr(e) => write!(&mut s4_buf, "ERR:{e}").unwrap_or(()),
                }
                if timed_out {
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {s1_buf} | {s4_buf} | — | — | — | — | — | — | **TIMEOUT** |",
                        case.shape, case.mode
                    );
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "TIMEOUT: linearity/{} ({}) exceeded {timeout_secs}s",
                        case.shape, case.mode
                    )
                    .unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                } else {
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {s1_buf} | {s4_buf} | — | — | — | — | — | — | **ERR** |",
                        case.shape, case.mode
                    );
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "ERR: linearity/{} ({}) failed (1x={s1_buf}, 4x={s4_buf})",
                        case.shape, case.mode
                    )
                    .unwrap_or(());
                    runner.gate_flags.push(std::mem::take(&mut err_buf));
                }
            }
        }
    }

    // Part 2b: Targeted Regression Linearity Gates (D vs 4D, M vs 4M, N vs 4N comment-audit)
    // and Part 3: Rule-Count (R vs 4R) DispatchTrie Scaling Gate.
    let mut gate_flags = runner.into_flags();
    gate_flags.extend(run_targeted_scaling_gates(scale));

    Ok(gate_flags)
}

macro_rules! sdk_entry {
    ($provider:expr, $lang:expr, $modules:expr) => {
        ryo_sdk::factory::new(
            SdkSettings {
                provider_name: ProviderName(String::from($lang)),
                workers: ExecutionWorkers::Single,
                cache: BatchCache::Off,
                screening: ScreeningPolicy::Screened,
                modules: $modules,
            },
            $provider,
            NoopSdkLoader,
            NoopSdkSink,
        )
    };
}

fn compile_inline_rules<R: RunEntryServicePort>(
    entry: &R,
    language_name: &str,
    queries: Vec<String>,
) -> Result<CompiledQuery, String> {
    let spec = QueryPackSpec {
        pack_rules: queries
            .into_iter()
            .enumerate()
            .map(|(idx, source)| {
                let mut name = String::with_capacity(16);
                write!(&mut name, "rule_{idx}").unwrap_or(());
                RuleSource {
                    rule_name: SdkRuleName(name),
                    rule_source: SdkRuleSource(source),
                }
            })
            .collect(),
        pack_settings: Vec::new(),
    };
    entry.compile(spec).map_err(|err| {
        let mut msg = String::with_capacity(96);
        write!(&mut msg, "{language_name}: compile error: {err}").unwrap_or(());
        msg
    })
}

fn median3(mut samples: [f64; 3]) -> f64 {
    samples.sort_unstable_by(f64::total_cmp);
    samples[1]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HitsDigest {
    raw_count: usize,
    dedup_count: usize,
    sha256_all: [u8; 32],
    sha256_dedup: [u8; 32],
}

struct HexPrefix([u8; 32]);

impl fmt::Display for HexPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0[..8] {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

pub(crate) struct PairMeasurement {
    t_a_ms: f64,
    t_b_ms: f64,
    hits_a: usize,
    hits_b: usize,
    alloc_count_b: u64,
    alloc_bytes_b: u64,
}

pub(crate) struct PairCase<'a, R> {
    runner: &'a R,
    program: &'a CompiledQuery,
    file: &'a str,
    bytes: &'a [u8],
}

struct TimingScratch {
    reports: Vec<Vec<FileFindings>>,
    flat_keys: Vec<(usize, usize, u32, u32)>,
    err_buf: String,
}

impl<R: RunEntryServicePort> PairCase<'_, R> {
    fn run_once(&mut self) -> Result<Vec<MatchHit>, String> {
        let report = self
            .runner
            .run(RunRequest {
                program: self.program.clone(),
                files: vec![SourceFile {
                    path: BatchPath(self.file.to_owned()),
                    source: BatchBytes(self.bytes.to_vec()),
                }],
                recording: ProfileRecording::Off,
            })
            .map_err(|err| {
                let mut msg = String::with_capacity(96);
                write!(&mut msg, "{}: execute failed: {err}", self.file).unwrap_or(());
                msg
            })?;
        Ok(report.files.into_iter().flat_map(|f| f.hits).collect())
    }

    fn run_timed_batch(
        &mut self,
        batch_idx: usize,
        iters_per_batch: usize,
        expected: &HitsDigest,
        scratch: &mut TimingScratch,
    ) -> Result<f64, String> {
        let template = RunRequest {
            program: self.program.clone(),
            files: vec![SourceFile {
                path: BatchPath(self.file.to_owned()),
                source: BatchBytes(self.bytes.to_vec()),
            }],
            recording: ProfileRecording::Off,
        };
        let requests = vec![template; iters_per_batch];

        scratch.reports.clear();
        let t0 = Instant::now();
        for req in requests {
            match self.runner.run(req) {
                Ok(report) => scratch.reports.push(std::hint::black_box(report.files)),
                Err(err) => {
                    scratch.err_buf.clear();
                    write!(&mut scratch.err_buf, "{}: execute failed: {err}", self.file)
                        .unwrap_or(());
                    return Err(std::mem::take(&mut scratch.err_buf));
                }
            }
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1_000.0;

        scratch.flat_keys.clear();
        scratch
            .flat_keys
            .extend(
                scratch
                    .reports
                    .drain(..)
                    .enumerate()
                    .flat_map(|(iter_idx, files)| {
                        files.into_iter().flat_map(move |f| {
                            f.hits
                                .into_iter()
                                .map(move |h| (iter_idx, h.rule.0, h.start.0, h.end.0))
                        })
                    }),
            );
        scratch.flat_keys.sort_unstable();

        if expected.raw_count == 0 {
            if let Some(&(bad_iter, _, _, _)) = scratch.flat_keys.first() {
                let got_count = scratch
                    .flat_keys
                    .iter()
                    .take_while(|&&(idx, _, _, _)| idx == bad_iter)
                    .count();
                scratch.err_buf.clear();
                write!(
                    &mut scratch.err_buf,
                    "{}: timed batch {batch_idx} iter {bad_iter} canonical finding digest mismatch: got (len={got_count}) expected (len=0)",
                    self.file
                ).unwrap_or(());
                return Err(std::mem::take(&mut scratch.err_buf));
            }
            return Ok(elapsed_ms);
        }

        if scratch.flat_keys.is_empty() {
            scratch.err_buf.clear();
            write!(
                &mut scratch.err_buf,
                "{}: timed batch {batch_idx} iter 0 canonical finding digest mismatch: got (len=0) expected (len={})",
                self.file, expected.raw_count
            ).unwrap_or(());
            return Err(std::mem::take(&mut scratch.err_buf));
        }

        let mut all_hasher = Sha256::new();
        let mut dedup_hasher = Sha256::new();
        let mut cur_iter = 0_usize;
        let mut raw_count = 0_usize;
        let mut dedup_count = 0_usize;
        let mut prev: Option<(usize, u32, u32)> = None;
        let mut buf = [0_u8; 16];

        for &(iter_idx, rule, start, end) in &scratch.flat_keys {
            if iter_idx != cur_iter {
                let got = HitsDigest {
                    raw_count,
                    dedup_count,
                    sha256_all: all_hasher.finalize_reset().into(),
                    sha256_dedup: dedup_hasher.finalize_reset().into(),
                };
                if &got != expected {
                    scratch.err_buf.clear();
                    write!(
                        &mut scratch.err_buf,
                        "{}: timed batch {batch_idx} iter {cur_iter} canonical finding digest mismatch: got (len={}, dedup={}, all={}, dedup_sha={}) expected (len={}, dedup={}, all={}, dedup_sha={})",
                        self.file,
                        got.raw_count,
                        got.dedup_count,
                        HexPrefix(got.sha256_all),
                        HexPrefix(got.sha256_dedup),
                        expected.raw_count,
                        expected.dedup_count,
                        HexPrefix(expected.sha256_all),
                        HexPrefix(expected.sha256_dedup),
                    ).unwrap_or(());
                    return Err(std::mem::take(&mut scratch.err_buf));
                }
                if iter_idx != cur_iter + 1 {
                    scratch.err_buf.clear();
                    write!(
                        &mut scratch.err_buf,
                        "{}: timed batch {batch_idx} iter {} canonical finding digest mismatch: got (len=0) expected (len={})",
                        self.file,
                        cur_iter + 1,
                        expected.raw_count
                    ).unwrap_or(());
                    return Err(std::mem::take(&mut scratch.err_buf));
                }
                cur_iter = iter_idx;
                raw_count = 0;
                dedup_count = 0;
                prev = None;
            }
            buf[0..8].copy_from_slice(&(rule as u64).to_le_bytes());
            buf[8..12].copy_from_slice(&start.to_le_bytes());
            buf[12..16].copy_from_slice(&end.to_le_bytes());
            all_hasher.update(buf);
            raw_count += 1;
            if prev != Some((rule, start, end)) {
                prev = Some((rule, start, end));
                dedup_count += 1;
                dedup_hasher.update(buf);
            }
        }

        let got = HitsDigest {
            raw_count,
            dedup_count,
            sha256_all: all_hasher.finalize().into(),
            sha256_dedup: dedup_hasher.finalize().into(),
        };
        if &got != expected {
            scratch.err_buf.clear();
            write!(
                &mut scratch.err_buf,
                "{}: timed batch {batch_idx} iter {cur_iter} canonical finding digest mismatch: got (len={}, dedup={}, all={}, dedup_sha={}) expected (len={}, dedup={}, all={}, dedup_sha={})",
                self.file,
                got.raw_count,
                got.dedup_count,
                HexPrefix(got.sha256_all),
                HexPrefix(got.sha256_dedup),
                expected.raw_count,
                expected.dedup_count,
                HexPrefix(expected.sha256_all),
                HexPrefix(expected.sha256_dedup),
            ).unwrap_or(());
            return Err(std::mem::take(&mut scratch.err_buf));
        }
        if cur_iter + 1 != iters_per_batch {
            scratch.err_buf.clear();
            write!(
                &mut scratch.err_buf,
                "{}: timed batch {batch_idx} iter {} canonical finding digest mismatch: got (len=0) expected (len={})",
                self.file,
                cur_iter + 1,
                expected.raw_count
            ).unwrap_or(());
            return Err(std::mem::take(&mut scratch.err_buf));
        }

        Ok(elapsed_ms)
    }
}

/// Compute canonical `(raw_count, dedup_count, sha256_all, sha256_dedup)` over `MatchHit`s so
/// swapping one finding for a duplicate of another (same vector length) fails immediately.
fn canonical_hits_digest(hits: &[MatchHit]) -> HitsDigest {
    let mut keys: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|h| (h.rule.0, h.start.0, h.end.0))
        .collect();
    keys.sort_unstable();
    let mut all_hasher = Sha256::new();
    let mut dedup_hasher = Sha256::new();
    let mut prev: Option<(usize, u32, u32)> = None;
    let mut dedup_count = 0_usize;
    let mut buf = [0_u8; 16];
    for (rule, start, end) in keys {
        buf[0..8].copy_from_slice(&(rule as u64).to_le_bytes());
        buf[8..12].copy_from_slice(&start.to_le_bytes());
        buf[12..16].copy_from_slice(&end.to_le_bytes());
        all_hasher.update(buf);
        if prev != Some((rule, start, end)) {
            prev = Some((rule, start, end));
            dedup_count += 1;
            dedup_hasher.update(buf);
        }
    }
    HitsDigest {
        raw_count: hits.len(),
        dedup_count,
        sha256_all: all_hasher.finalize().into(),
        sha256_dedup: dedup_hasher.finalize().into(),
    }
}

fn verify_hits_digest(
    file: &str,
    label: &str,
    actual: &[MatchHit],
    expected: &HitsDigest,
) -> Result<(), String> {
    let got = canonical_hits_digest(actual);
    if &got != expected {
        let mut msg = String::with_capacity(192);
        write!(
            &mut msg,
            "{file}: {label} canonical finding digest mismatch: got (len={}, dedup={}, all={}, dedup_sha={}) expected (len={}, dedup={}, all={}, dedup_sha={})",
            got.raw_count,
            got.dedup_count,
            HexPrefix(got.sha256_all),
            HexPrefix(got.sha256_dedup),
            expected.raw_count,
            expected.dedup_count,
            HexPrefix(expected.sha256_all),
            HexPrefix(expected.sha256_dedup),
        ).unwrap_or(());
        return Err(msg);
    }
    Ok(())
}

/// Measure interleaved `(small, large)` execution batches in milliseconds using median-of-3
/// batches to eliminate thermal/scheduling noise while enforcing empirical linearity,
/// plus exclusive single-execution allocation count and bytes for the `4x` workload.
pub(crate) fn measure_interleaved_pair<Ra: RunEntryServicePort, Rb: RunEntryServicePort>(
    mut case_a: PairCase<'_, Ra>,
    mut case_b: PairCase<'_, Rb>,
    iters_per_batch: usize,
) -> Result<PairMeasurement, String> {
    let warmup_hits_a = case_a.run_once()?;
    let digest_a = canonical_hits_digest(&warmup_hits_a);
    let hits_a = digest_a.raw_count;
    drop(warmup_hits_a);

    let warmup_hits_b = case_b.run_once()?;
    let digest_b = canonical_hits_digest(&warmup_hits_b);
    let hits_b = digest_b.raw_count;
    drop(warmup_hits_b);

    let (alloc_count_b, alloc_bytes_b) = {
        let guard = AllocTrackingGuard::enable();
        let (c0, b0) = exclusive::thread_alloc_totals();
        let alloc_hits_b = std::hint::black_box(case_b.run_once()?);
        let (c1, b1) = exclusive::thread_alloc_totals();
        drop(guard);
        verify_hits_digest(case_b.file, "alloc probe", &alloc_hits_b, &digest_b)?;
        (c1.wrapping_sub(c0), b1.wrapping_sub(b0))
    };

    let mut scratch = TimingScratch {
        reports: Vec::with_capacity(iters_per_batch),
        flat_keys: Vec::with_capacity(
            iters_per_batch.saturating_mul(digest_a.raw_count.max(digest_b.raw_count)),
        ),
        err_buf: String::with_capacity(256),
    };

    let a0 = case_a.run_timed_batch(0, iters_per_batch, &digest_a, &mut scratch)?;
    let b0 = case_b.run_timed_batch(0, iters_per_batch, &digest_b, &mut scratch)?;
    let a1 = case_a.run_timed_batch(1, iters_per_batch, &digest_a, &mut scratch)?;
    let b1 = case_b.run_timed_batch(1, iters_per_batch, &digest_b, &mut scratch)?;
    let a2 = case_a.run_timed_batch(2, iters_per_batch, &digest_a, &mut scratch)?;
    let b2 = case_b.run_timed_batch(2, iters_per_batch, &digest_b, &mut scratch)?;

    Ok(PairMeasurement {
        t_a_ms: median3([a0, a1, a2]),
        t_b_ms: median3([b0, b1, b2]),
        hits_a,
        hits_b,
        alloc_count_b,
        alloc_bytes_b,
    })
}

struct TargetedLinearityResult {
    name: &'static str,
    mode: &'static str,
    scale_desc: String,
    t_small_ms: f64,
    t_large_ms: f64,
    ratio: f64,
    max_ratio: f64,
    alloc_count_large: u64,
    alloc_bytes_large: u64,
    hits_small: usize,
    hits_large: usize,
}

fn run_yaml_deep_ancestor_gate(scale: f64) -> Result<TargetedLinearityResult, String> {
    let d_small = scaled(250, scale).max(20);
    let d_large = scaled(1000, scale).max(d_small * 4);
    let make_yaml = |depth: usize| -> String {
        let mut s = String::with_capacity(depth * 2 + 4);
        for _ in 0..depth {
            s.push('[');
        }
        s.push('0');
        for _ in 0..depth {
            s.push(']');
        }
        s.push('\n');
        s
    };
    let src_small = make_yaml(d_small);
    let src_large = make_yaml(d_large);

    let queries = vec![String::from(
        "match s: \"flow-sequence\" {\n    ancestor document\n};\nemit s;\n",
    )];
    let provider = ryo_yaml::factory::new(InstrumentsOff);
    let runner_a = sdk_entry!(&provider, "yaml", Vec::new());
    let runner_b = sdk_entry!(&provider, "yaml", Vec::new());
    let prog = compile_inline_rules(&runner_a, "yaml", queries)?;

    let m = measure_interleaved_pair(
        PairCase {
            runner: &runner_a,
            program: &prog,
            file: "deep_1x.yaml",
            bytes: src_small.as_bytes(),
        },
        PairCase {
            runner: &runner_b,
            program: &prog,
            file: "deep_4x.yaml",
            bytes: src_large.as_bytes(),
        },
        10,
    )?;
    if m.hits_a != d_small || m.hits_b != d_large {
        let mut msg = String::with_capacity(96);
        write!(
            &mut msg,
            "yaml_deep_ancestor expected ({d_small}, {d_large}) hits, got ({}, {})",
            m.hits_a, m.hits_b
        )
        .unwrap_or(());
        return Err(msg);
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    let mut scale_desc = String::with_capacity(32);
    write!(&mut scale_desc, "D={d_small} -> {d_large}").unwrap_or(());
    Ok(TargetedLinearityResult {
        name: "yaml_deep_ancestor",
        mode: "yaml",
        scale_desc,
        t_small_ms: m.t_a_ms,
        t_large_ms: m.t_b_ms,
        ratio,
        max_ratio: LINEARITY_MAX_RATIO,
        alloc_count_large: m.alloc_count_b,
        alloc_bytes_large: m.alloc_bytes_b,
        hits_small: m.hits_a,
        hits_large: m.hits_b,
    })
}

fn run_py_overlap_screen_gate(scale: f64) -> Result<TargetedLinearityResult, String> {
    let m_small = scaled(50_000, scale).max(4_000);
    let m_large = scaled(200_000, scale).max(m_small * 4);
    let make_py = |len: usize| -> String {
        let mut s = String::with_capacity(len + 8);
        s.push_str("S = \"");
        for _ in 0..len {
            s.push('a');
        }
        s.push_str("\"\n");
        s
    };
    let src_small = make_py(m_small);
    let src_large = make_py(m_large);

    let long_needle = "a".repeat(2_000);
    let mut query_long = String::with_capacity(long_needle.len() + 64);
    write!(
        &mut query_long,
        "match n: name where n.static_name = \"{long_needle}\";\nemit n;\n"
    )
    .unwrap_or(());
    let queries = vec![
        query_long,
        String::from("match n: name where n.static_name = \"absent_sibling_zzzzzz\";\nemit n;\n"),
    ];
    let worker = ryo_python::factory::new(
        InstrumentsOff,
        PythonSettings::new(PythonTargetVersion::Py312),
    );
    let runner_a = sdk_entry!(&worker, "python", Vec::new());
    let runner_b = sdk_entry!(&worker, "python", Vec::new());
    let prog = compile_inline_rules(&runner_a, "python", queries)?;
    if prog.compiled_profile.screened_clauses.0 < 2 {
        let mut msg = String::with_capacity(96);
        write!(
            &mut msg,
            "py_overlap_screen expected >= 2 screened clauses, got {}",
            prog.compiled_profile.screened_clauses.0
        )
        .unwrap_or(());
        return Err(msg);
    }

    let m = measure_interleaved_pair(
        PairCase {
            runner: &runner_a,
            program: &prog,
            file: "overlap_1x.py",
            bytes: src_small.as_bytes(),
        },
        PairCase {
            runner: &runner_b,
            program: &prog,
            file: "overlap_4x.py",
            bytes: src_large.as_bytes(),
        },
        25,
    )?;
    if m.hits_a != 0 || m.hits_b != 0 {
        let mut msg = String::with_capacity(96);
        write!(
            &mut msg,
            "py_overlap_screen expected (0, 0) hits, got ({}, {})",
            m.hits_a, m.hits_b
        )
        .unwrap_or(());
        return Err(msg);
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    let mut scale_desc = String::with_capacity(32);
    write!(&mut scale_desc, "M={m_small} -> {m_large}").unwrap_or(());
    Ok(TargetedLinearityResult {
        name: "py_overlap_screen",
        mode: "python",
        scale_desc,
        t_small_ms: m.t_a_ms,
        t_large_ms: m.t_b_ms,
        ratio,
        max_ratio: LINEARITY_MAX_RATIO,
        alloc_count_large: m.alloc_count_b,
        alloc_bytes_large: m.alloc_bytes_b,
        hits_small: m.hits_a,
        hits_large: m.hits_b,
    })
}

fn run_py_ruf100_audit_gate(scale: f64) -> Result<TargetedLinearityResult, String> {
    let n_small = scaled(1_500, scale).max(50);
    let n_large = scaled(6_000, scale).max(n_small * 4);
    let make_py = |lines: usize| -> String {
        let mut s = String::with_capacity(lines * 28);
        for i in 0..lines {
            writeln!(&mut s, "import x_{i}  # noqa: E501").unwrap_or(());
        }
        s
    };
    let src_small = make_py(n_small);
    let src_large = make_py(n_large);

    let pack: PathBuf = canonical_pack_dir("python", "ruff");
    let module_entries = module_paths(&pack, None, Some("python/ruff"))?;
    let mut modules = Vec::with_capacity(module_entries.len());
    let mut err_buf = String::with_capacity(128);
    let mut file = PathBuf::with_capacity(128);
    for (key, rel) in module_entries {
        file.clear();
        file.push(&pack);
        file.push(rel);
        if file.is_file() {
            let meta = match fs::metadata(&file) {
                Ok(m) => m,
                Err(err) => {
                    err_buf.clear();
                    write!(&mut err_buf, "stat {}: {err}", file.display()).unwrap_or(());
                    return Err(err_buf);
                }
            };
            if meta.len() > MAX_RULE_FILE_BYTES {
                err_buf.clear();
                write!(
                    &mut err_buf,
                    "read {}: exceeds {MAX_RULE_FILE_BYTES} bytes",
                    file.display()
                )
                .unwrap_or(());
                return Err(err_buf);
            }
            let body = match fs::read_to_string(&file) {
                Ok(b) => b,
                Err(err) => {
                    err_buf.clear();
                    write!(&mut err_buf, "read {}: {err}", file.display()).unwrap_or(());
                    return Err(err_buf);
                }
            };
            modules.push(QueryModule {
                module_name: SdkModuleName(key),
                module_source: SdkModuleSource(body),
            });
        }
    }

    let f401_path = pack.join("rules/F401/query.ryoql");
    let f401_meta = fs::metadata(&f401_path).map_err(|err| {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "stat F401: {err}").unwrap_or(());
        msg
    })?;
    if f401_meta.len() > MAX_RULE_FILE_BYTES {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "read F401: exceeds {MAX_RULE_FILE_BYTES} bytes").unwrap_or(());
        return Err(msg);
    }
    let f401 = fs::read_to_string(&f401_path).map_err(|err| {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "read F401: {err}").unwrap_or(());
        msg
    })?;

    let ruf100_path = pack.join("rules/RUF100/query.ryoql");
    let ruf100_meta = fs::metadata(&ruf100_path).map_err(|err| {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "stat RUF100: {err}").unwrap_or(());
        msg
    })?;
    if ruf100_meta.len() > MAX_RULE_FILE_BYTES {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "read RUF100: exceeds {MAX_RULE_FILE_BYTES} bytes").unwrap_or(());
        return Err(msg);
    }
    let ruf100 = fs::read_to_string(&ruf100_path).map_err(|err| {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "read RUF100: {err}").unwrap_or(());
        msg
    })?;

    let worker = ryo_python::factory::new(
        InstrumentsOff,
        PythonSettings::new(PythonTargetVersion::Py312),
    );
    let runner = sdk_entry!(&worker, "python", modules);
    let prog = compile_inline_rules(&runner, "python", vec![f401, ruf100])?;

    let m = measure_interleaved_pair(
        PairCase {
            runner: &runner,
            program: &prog,
            file: "ruf100_1x.py",
            bytes: src_small.as_bytes(),
        },
        PairCase {
            runner: &runner,
            program: &prog,
            file: "ruf100_4x.py",
            bytes: src_large.as_bytes(),
        },
        2,
    )?;
    if m.hits_a < n_small * 2 || m.hits_b < n_large * 2 {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_ruf100_audit expected >= ({}, {}) F401+RUF100 hits, got ({}, {})",
            n_small * 2,
            n_large * 2,
            m.hits_a,
            m.hits_b
        )
        .unwrap_or(());
        return Err(msg);
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    let mut scale_desc = String::with_capacity(32);
    write!(&mut scale_desc, "N={n_small} -> {n_large}").unwrap_or(());
    Ok(TargetedLinearityResult {
        name: "py_ruf100_audit",
        mode: "python (F401+RUF100)",
        scale_desc,
        t_small_ms: m.t_a_ms,
        t_large_ms: m.t_b_ms,
        ratio,
        max_ratio: LINEARITY_MAX_RATIO,
        alloc_count_large: m.alloc_count_b,
        alloc_bytes_large: m.alloc_bytes_b,
        hits_small: m.hits_a,
        hits_large: m.hits_b,
    })
}

/// Measures **discriminated-name** `DispatchTrie` `O(1)` lookup scaling as rule count grows
/// `R=5 -> R=20` on a fixed Python AST. Each rule pins a distinct `f.static_name = "target_XX"`
/// so the trie dispatches each call site in `O(1)` independent of `R`; this intentionally tests
/// discriminated `DispatchTrie` fan-out rather than indistinguishable-root dispatch (where rules
/// share the same root kind without a discriminating selector and candidate iteration scales with
/// surviving rules).
fn run_rule_count_scaling_gate() -> Result<(TargetedLinearityResult, usize), String> {
    // Fixed synthetic Python AST (~2,000 AST nodes: 400 call statements × ~5 nodes each).
    let total_calls = 400_usize;
    let r_small = 5_usize;
    let r_large = 20_usize;
    let mut src = String::with_capacity(total_calls * 20);
    for i in 0..total_calls {
        if i < r_large {
            writeln!(&mut src, "target_{i:02}(1, 2)").unwrap_or(());
        } else {
            writeln!(&mut src, "miss_{i:03}(1, 2)").unwrap_or(());
        }
    }

    let make_rules = |count: usize| -> Vec<String> {
        (0..count)
            .map(|i| {
                let mut rule = String::with_capacity(96);
                write!(
                    &mut rule,
                    "match c: call {{\n    func: f: name where f.static_name = \"target_{i:02}\"\n}};\nemit c;\n"
                ).unwrap_or(());
                rule
            })
            .collect()
    };

    let worker = ryo_python::factory::new(
        InstrumentsOff,
        PythonSettings::new(PythonTargetVersion::Py312),
    );
    let runner_small = sdk_entry!(&worker, "python", Vec::new());
    let runner_large = sdk_entry!(&worker, "python", Vec::new());
    let prog_small = compile_inline_rules(&runner_small, "python", make_rules(r_small))?;
    let prog_large = compile_inline_rules(&runner_large, "python", make_rules(r_large))?;
    if prog_small.compiled_rule_count.0 != r_small || prog_large.compiled_rule_count.0 != r_large {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_rule_count_scaling loaded ({}, {}) rules, expected ({r_small}, {r_large})",
            prog_small.compiled_rule_count.0, prog_large.compiled_rule_count.0
        )
        .unwrap_or(());
        return Err(msg);
    }

    // Confirm AST node count via SDK RecordedProfile.
    let prof_report = runner_large
        .run(RunRequest {
            program: prog_large.clone(),
            files: vec![SourceFile {
                path: BatchPath(String::from("rule_scale.py")),
                source: BatchBytes(src.as_bytes().to_vec()),
            }],
            recording: ProfileRecording::On,
        })
        .map_err(|err| {
            let mut msg = String::with_capacity(96);
            write!(&mut msg, "rule_scale profile failed: {err}").unwrap_or(());
            msg
        })?;
    let RecordedProfile::Recorded(prof) = prof_report.profile else {
        return Err(String::from("py_rule_count_scaling missing profile"));
    };
    let nodes_visited = prof.nodes_visited.0;
    if nodes_visited == 0 {
        return Err(String::from("py_rule_count_scaling visited 0 AST nodes"));
    }

    let m = measure_interleaved_pair(
        PairCase {
            runner: &runner_small,
            program: &prog_small,
            file: "rule_scale_5r.py",
            bytes: src.as_bytes(),
        },
        PairCase {
            runner: &runner_large,
            program: &prog_large,
            file: "rule_scale_20r.py",
            bytes: src.as_bytes(),
        },
        50,
    )?;
    if m.hits_a == 0 || m.hits_b == 0 || m.hits_a != r_small || m.hits_b != r_large {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_rule_scaling expected non-zero ({r_small}, {r_large}) hits, got ({}, {})",
            m.hits_a, m.hits_b
        )
        .unwrap_or(());
        return Err(msg);
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    let mut scale_desc = String::with_capacity(48);
    write!(
        &mut scale_desc,
        "R={r_small} -> {r_large} (nodes={nodes_visited})"
    )
    .unwrap_or(());
    Ok((
        TargetedLinearityResult {
            name: "py_rule_count_scaling",
            mode: "python (DispatchTrie discriminated)",
            scale_desc,
            t_small_ms: m.t_a_ms,
            t_large_ms: m.t_b_ms,
            ratio,
            max_ratio: RULE_SCALING_MAX_RATIO,
            alloc_count_large: m.alloc_count_b,
            alloc_bytes_large: m.alloc_bytes_b,
            hits_small: m.hits_a,
            hits_large: m.hits_b,
        },
        nodes_visited,
    ))
}

/// Measures **indistinguishable-selector** shared-kind root dispatch as rule count grows
/// `R=5 -> R=20` on a fixed Python AST where every rule targets `call` without a discriminating
/// root selector. Verifies linear `O(R)` dispatch/time scaling (never superlinear), exact hit
/// multiplicity (`total_calls * R`), and exact `anchor_dispatches` linearity (`4x`).
fn run_indistinguishable_root_dispatch_gate() -> Result<(TargetedLinearityResult, usize), String> {
    let total_calls = 400_usize;
    let r_small = 5_usize;
    let r_large = 20_usize;
    let mut src = String::with_capacity(total_calls * 20);
    for i in 0..total_calls {
        writeln!(&mut src, "call_{i:03}(1, 2)").unwrap_or(());
    }

    let make_rules = |count: usize| -> Vec<String> {
        (0..count)
            .map(|_| String::from("match c: call {\n    func: f: name\n};\nemit c;\n"))
            .collect()
    };

    let worker = ryo_python::factory::new(
        InstrumentsOff,
        PythonSettings::new(PythonTargetVersion::Py312),
    );
    let runner_small = sdk_entry!(&worker, "python", Vec::new());
    let runner_large = sdk_entry!(&worker, "python", Vec::new());
    let prog_small = compile_inline_rules(&runner_small, "python", make_rules(r_small))?;
    let prog_large = compile_inline_rules(&runner_large, "python", make_rules(r_large))?;
    if prog_small.compiled_rule_count.0 != r_small || prog_large.compiled_rule_count.0 != r_large {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_shared_root_dispatch loaded ({}, {}) rules, expected ({r_small}, {r_large})",
            prog_small.compiled_rule_count.0, prog_large.compiled_rule_count.0
        )
        .unwrap_or(());
        return Err(msg);
    }

    let rep_s = runner_small
        .run(RunRequest {
            program: prog_small.clone(),
            files: vec![SourceFile {
                path: BatchPath(String::from("shared_root_5r.py")),
                source: BatchBytes(src.as_bytes().to_vec()),
            }],
            recording: ProfileRecording::On,
        })
        .map_err(|err| {
            let mut msg = String::with_capacity(96);
            write!(&mut msg, "shared_root_5r profile failed: {err}").unwrap_or(());
            msg
        })?;
    let rep_l = runner_large
        .run(RunRequest {
            program: prog_large.clone(),
            files: vec![SourceFile {
                path: BatchPath(String::from("shared_root_20r.py")),
                source: BatchBytes(src.as_bytes().to_vec()),
            }],
            recording: ProfileRecording::On,
        })
        .map_err(|err| {
            let mut msg = String::with_capacity(96);
            write!(&mut msg, "shared_root_20r profile failed: {err}").unwrap_or(());
            msg
        })?;
    let hits_s_len: usize = rep_s.files.iter().map(|f| f.hits.len()).sum();
    let hits_l_len: usize = rep_l.files.iter().map(|f| f.hits.len()).sum();
    if hits_s_len != total_calls * r_small || hits_l_len != total_calls * r_large {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_shared_root_dispatch profile expected ({}, {}) hits, got ({}, {})",
            total_calls * r_small,
            total_calls * r_large,
            hits_s_len,
            hits_l_len
        )
        .unwrap_or(());
        return Err(msg);
    }
    let (RecordedProfile::Recorded(prof_small), RecordedProfile::Recorded(prof_large)) =
        (rep_s.profile, rep_l.profile)
    else {
        return Err(String::from("py_shared_root_dispatch missing profile"));
    };
    let nodes_visited = prof_large.nodes_visited.0;
    if nodes_visited == 0 || prof_small.nodes_visited.0 != nodes_visited {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_shared_root_dispatch nodes_visited mismatch: 5r={} 20r={nodes_visited}",
            prof_small.nodes_visited.0
        )
        .unwrap_or(());
        return Err(msg);
    }
    if prof_small.anchor_dispatches.0 == 0
        || prof_large.anchor_dispatches.0 != prof_small.anchor_dispatches.0 * 4
    {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_shared_root_dispatch anchor_dispatches expected exact 4x scaling: 5r={} 20r={}",
            prof_small.anchor_dispatches.0, prof_large.anchor_dispatches.0
        )
        .unwrap_or(());
        return Err(msg);
    }

    let m = measure_interleaved_pair(
        PairCase {
            runner: &runner_small,
            program: &prog_small,
            file: "shared_root_5r.py",
            bytes: src.as_bytes(),
        },
        PairCase {
            runner: &runner_large,
            program: &prog_large,
            file: "shared_root_20r.py",
            bytes: src.as_bytes(),
        },
        20,
    )?;
    if m.hits_a != total_calls * r_small || m.hits_b != total_calls * r_large {
        let mut msg = String::with_capacity(128);
        write!(
            &mut msg,
            "py_shared_root_dispatch expected ({}, {}) hits, got ({}, {})",
            total_calls * r_small,
            total_calls * r_large,
            m.hits_a,
            m.hits_b
        )
        .unwrap_or(());
        return Err(msg);
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    let mut scale_desc = String::with_capacity(80);
    write!(
        &mut scale_desc,
        "R={r_small} -> {r_large} (nodes={nodes_visited}, dispatches={}->{})",
        prof_small.anchor_dispatches.0, prof_large.anchor_dispatches.0
    )
    .unwrap_or(());
    Ok((
        TargetedLinearityResult {
            name: "py_shared_root_dispatch",
            mode: "python (shared-kind indistinguishable)",
            scale_desc,
            t_small_ms: m.t_a_ms,
            t_large_ms: m.t_b_ms,
            ratio,
            max_ratio: LINEARITY_MAX_RATIO,
            alloc_count_large: m.alloc_count_b,
            alloc_bytes_large: m.alloc_bytes_b,
            hits_small: m.hits_a,
            hits_large: m.hits_b,
        },
        nodes_visited,
    ))
}

pub(crate) fn run_targeted_scaling_gates(scale: f64) -> Vec<String> {
    println!();
    println!("### Part 3: Targeted Linearity (D/M/N) & Rule-Count (R vs 4R) Scaling Gates");
    println!();
    println!(
        "| Gate | Mode | Scale | t(1x) ms | t(4x) ms | Ratio | Max | Allocs (4x) | Alloc (KB) | Hits (1x -> 4x) | Status |"
    );
    println!("|---|---|---|---:|---:|---:|---:|---:|---:|---|---|");

    let results = [
        run_yaml_deep_ancestor_gate(scale),
        run_py_overlap_screen_gate(scale),
        run_py_ruf100_audit_gate(scale),
        run_rule_count_scaling_gate().map(|(res, _)| res),
        run_indistinguishable_root_dispatch_gate().map(|(res, _)| res),
    ];

    let mut gate_flags = Vec::with_capacity(results.len());
    let mut flag_buf = String::with_capacity(192);
    for res in results {
        match res {
            Ok(r) => {
                let failed = r.ratio > r.max_ratio;
                let status = if failed { "**NON-LINEAR**" } else { "OK" };
                println!(
                    "| {} | {} | {} | {:.2} | {:.2} | {:.2}x | {:.1}x | {} | {:.1} | {} -> {} | {status} |",
                    r.name,
                    r.mode,
                    r.scale_desc,
                    r.t_small_ms,
                    r.t_large_ms,
                    r.ratio,
                    r.max_ratio,
                    r.alloc_count_large,
                    r.alloc_bytes_large as f64 / 1_024.0,
                    r.hits_small,
                    r.hits_large
                );
                if failed {
                    flag_buf.clear();
                    write!(
                        &mut flag_buf,
                        "NON-LINEAR: targeted/{} ({}) {} t1={:.2}ms, t4={:.2}ms, ratio={:.2}x > {:.1}x",
                        r.name,
                        r.mode,
                        r.scale_desc,
                        r.t_small_ms,
                        r.t_large_ms,
                        r.ratio,
                        r.max_ratio
                    ).unwrap_or(());
                    gate_flags.push(std::mem::take(&mut flag_buf));
                }
            }
            Err(err) => {
                println!("| targeted | — | — | — | — | — | — | — | — | — | **ERR** |");
                flag_buf.clear();
                write!(&mut flag_buf, "ERR: targeted scaling gate failed: {err}").unwrap_or(());
                gate_flags.push(std::mem::take(&mut flag_buf));
            }
        }
    }
    gate_flags
}

/// Entry point for `e2e-shootout edge-gate`.
pub(crate) fn run_edge_gate(args: &[String]) -> Result<(), String> {
    let cli = parse_edge_gate_cli(args)?;
    let binary: PathBuf = env::current_exe().map_err(|err| {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "failed to locate current_exe: {err}").unwrap_or(());
        msg
    })?;
    let tmp_dir = tempfile::tempdir().map_err(|err| {
        let mut msg = String::with_capacity(64);
        write!(&mut msg, "failed to create tempdir: {err}").unwrap_or(());
        msg
    })?;
    let synth_dir = tmp_dir.path().join("synthetic");
    generate_synthetic_torture_fixtures(&synth_dir, cli.scale)?;

    let gate_flags = run_edge_gate_on_dir(
        &binary,
        &synth_dir,
        tmp_dir.path(),
        cli.scale,
        cli.timeout_secs,
    )?;

    println!();
    println!("### Gate Summary");
    if gate_flags.is_empty() {
        println!(
            "- All engine-edge gates OK (all packs compiled cleanly; no NON-LINEAR, TIMEOUT, or ERR flags)."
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
                "Engine-edge gate enforcement failed ({} violation(s)).",
                gate_flags.len()
            )
            .unwrap_or(());
            Err(msg)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_edge_packs_exist_with_25_rules_total() {
        let root = locate_repo_root().unwrap();
        let pack_root = root.join("tools/perf/e2e-gate/engine-edge-pack");
        let mut total_rules = 0;
        for smoke in &SMOKE_PACKS {
            let rules_dir = pack_root.join(smoke.pack_subdir).join("rules");
            assert!(rules_dir.is_dir(), "missing {}", rules_dir.display());
            let count = fs::read_dir(&rules_dir)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| e.path().join("query.ryoql").is_file())
                .count();
            assert!(count > 0, "no rules in {}", rules_dir.display());
            total_rules += count;
        }
        assert_eq!(total_rules, 25);
    }

    #[test]
    fn parse_edge_gate_cli_flags() {
        let args: Vec<String> = ["--enforce", "--scale", "0.5", "--timeout", "20"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let cli = parse_edge_gate_cli(&args).unwrap();
        assert!(cli.enforce);
        assert!((cli.scale - 0.5).abs() < 1e-9);
        assert_eq!(cli.timeout_secs, 20);
    }

    #[test]
    fn targeted_scaling_gates_run_and_verify_expected_hits() {
        let yaml_res = run_yaml_deep_ancestor_gate(0.1).expect("yaml_deep_ancestor");
        assert!(yaml_res.hits_small >= 20);
        assert_eq!(yaml_res.hits_large, yaml_res.hits_small * 4);

        let overlap_res = run_py_overlap_screen_gate(0.1).expect("py_overlap_screen");
        assert!(overlap_res.t_small_ms >= 0.0 && overlap_res.t_large_ms >= 0.0);

        let ruf_res = run_py_ruf100_audit_gate(0.05).expect("py_ruf100_audit");
        assert!(ruf_res.hits_small >= 100);
        assert_eq!(ruf_res.hits_large, ruf_res.hits_small * 4);

        let (rule_res, nodes) = run_rule_count_scaling_gate().expect("py_rule_count_scaling");
        assert!(nodes >= 1_500, "expected ~2000 AST nodes, got {nodes}");
        assert_eq!(rule_res.hits_small, 5);
        assert_eq!(rule_res.hits_large, 20);

        let (shared_res, shared_nodes) =
            run_indistinguishable_root_dispatch_gate().expect("py_shared_root_dispatch");
        assert!(shared_nodes >= 1_500);
        assert_eq!(shared_res.hits_small, 2_000);
        assert_eq!(shared_res.hits_large, 8_000);
    }

    #[test]
    fn edge_gate_digest_rejects_duplicate_substitution_preserving_hit_length() {
        use ryo_sdk::query::{ByteOffset, HitIdentity, NodeKindCode, RuleIndex};

        let make_hit = |rule: usize, start: u32, end: u32| MatchHit {
            rule: RuleIndex(rule),
            id: HitIdentity {
                anchor_start: ByteOffset(start),
                anchor_end: ByteOffset(end),
                anchor_kind: NodeKindCode(1_u16),
            },
            start: ByteOffset(start),
            end: ByteOffset(end),
        };
        let warmup = vec![make_hit(0, 0, 5), make_hit(1, 10, 15)];
        let expected = canonical_hits_digest(&warmup);

        // Same vector length (2), but second finding replaced with a duplicate of the first.
        let substituted = vec![make_hit(0, 0, 5), make_hit(0, 0, 5)];
        let err = verify_hits_digest("sample.py", "timed batch 0 iter 0", &substituted, &expected)
            .expect_err("duplicate substitution preserving len must fail");
        assert!(err.contains("canonical finding digest mismatch"), "{err}");
    }
}
