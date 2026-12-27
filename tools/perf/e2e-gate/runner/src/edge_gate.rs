//! Pure-Rust Synthetic Engine-Edge Stress Gate (`e2e-shootout edge-gate`).
//!
//! Replaces `run_engine_edge_gate.sh`: compiles and executes all 3 synthetic engine-edge
//! stress packs (`tools/perf/e2e-gate/engine-edge-pack/{python,json,typescript}`, 25 rules)
//! against deterministic adversarial stress shapes and empirical `(N, 4N)` linearity pairs
//! to catch any `O(N^2)` regression in the Ryo engine itself.

use crate::all_packs::canonical_pack_dir;
use crate::gate::locate_repo_root;
use crate::torture_suite::{
    ChildOutcome, TortureChildMetrics, generate_synthetic_torture_fixtures, parse_child_metrics,
    run_child_with_timeout, scaled,
};
use crate::{AllocTrackingGuard, module_paths, structural};
use instrumentation::Off as InstrumentsOff;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort as _;
use ryo_operators::direct_match::schema::{DirectProgram, ExecutionProfile, FileContext};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_python::settings::{PythonTargetVersion, Settings as PythonSettings};
use ryo_relations::description::types::LanguageName;
use ryo_ryoql::pattern;
use sha2::{Digest as _, Sha256};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const LINEARITY_MIN_MS: f64 = 50.0;
const LINEARITY_MAX_RATIO: f64 = 6.5;
const RULE_SCALING_MAX_RATIO: f64 = 3.5;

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
                    "Usage: e2e-shootout edge-gate [--enforce] [--scale <f64>] [--timeout <secs>]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown edge-gate argument: {other}")),
        }
        i += 1;
    }
    Ok(cli)
}

fn run_pack_case(
    binary: &Path,
    mode: &str,
    pack_dir: &Path,
    repo_root: &Path,
    rel_file: &str,
    list_file: &Path,
    timeout: Duration,
) -> Result<Result<TortureChildMetrics, String>, String> {
    fs::write(list_file, format!("{rel_file}\n"))
        .map_err(|err| format!("failed to write {}: {err}", list_file.display()))?;
    let args = vec![
        String::from("--mode"),
        mode.to_owned(),
        String::from("--pack-dir"),
        pack_dir.display().to_string(),
        String::from("--repo-root"),
        repo_root.display().to_string(),
        String::from("--files-list"),
        list_file.display().to_string(),
        String::from("--workers"),
        String::from("1"),
        String::from("--profile-stages"),
    ];
    match run_child_with_timeout(binary, &args, timeout)? {
        ChildOutcome::TimedOut => Ok(Err(String::from("TIMEOUT"))),
        ChildOutcome::Finished { rc, stdout, .. } => {
            if rc != 0 {
                return Ok(Err(format!("ERR:{rc}")));
            }
            match parse_child_metrics(&stdout) {
                Ok(m) => Ok(Ok(m)),
                Err(err) => Ok(Err(format!("ERR:{err}"))),
            }
        }
    }
}

fn verify_pack_compile(
    binary: &Path,
    smoke: &SmokePack,
    pack_dir: &Path,
    smoke_dir: &Path,
    tmp_dir: &Path,
    timeout: Duration,
    gate_flags: &mut Vec<String>,
) -> Result<(), String> {
    let list_file = tmp_dir.join(format!("smoke_{}.list", smoke.label));
    fs::write(&list_file, format!("{}\n", smoke.file_name))
        .map_err(|err| format!("failed to write {}: {err}", list_file.display()))?;
    let args = vec![
        String::from("--mode"),
        smoke.mode.to_owned(),
        String::from("--pack-dir"),
        pack_dir.display().to_string(),
        String::from("--repo-root"),
        smoke_dir.display().to_string(),
        String::from("--files-list"),
        list_file.display().to_string(),
        String::from("--workers"),
        String::from("1"),
    ];
    match run_child_with_timeout(binary, &args, timeout)? {
        ChildOutcome::TimedOut => {
            let msg = format!(
                "COMPILE_ERR: {} ({}, {}) timed out after {}s",
                smoke.label,
                smoke.mode,
                pack_dir.display(),
                timeout.as_secs()
            );
            eprintln!("ERROR: {msg}");
            gate_flags.push(msg);
        }
        ChildOutcome::Finished { rc, stderr, .. } if rc != 0 => {
            let detail: String = stderr
                .replace('\n', " ")
                .chars()
                .take(240)
                .collect::<String>()
                .trim()
                .to_owned();
            let msg = format!(
                "COMPILE_ERR: {} ({}, {}) rc={rc}: {detail}",
                smoke.label,
                smoke.mode,
                pack_dir.display()
            );
            eprintln!(
                "ERROR: Engine-edge pack '{}' failed to compile/run (rc={rc}): {detail}",
                smoke.label
            );
            gate_flags.push(msg);
        }
        ChildOutcome::Finished { .. } => {}
    }
    Ok(())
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
    let repo_root = locate_repo_root()?;
    let pack_root = repo_root.join("tools/perf/e2e-gate/engine-edge-pack");
    if !pack_root.is_dir() {
        return Err(format!(
            "engine-edge-pack directory not found: {}",
            pack_root.display()
        ));
    }

    let timeout = Duration::from_secs(timeout_secs);
    let mut gate_flags: Vec<String> = Vec::new();

    // Phase 0: Verify every engine-edge pack compiles & runs cleanly on a tiny smoke file.
    let smoke_dir = tmp_dir.join("edge_smoke");
    fs::create_dir_all(&smoke_dir)
        .map_err(|err| format!("failed to create {}: {err}", smoke_dir.display()))?;
    for smoke in &SMOKE_PACKS {
        fs::write(smoke_dir.join(smoke.file_name), smoke.content)
            .map_err(|err| format!("failed to write smoke file {}: {err}", smoke.file_name))?;
        let pack_dir = pack_root.join(smoke.pack_subdir);
        verify_pack_compile(
            binary,
            smoke,
            &pack_dir,
            &smoke_dir,
            tmp_dir,
            timeout,
            &mut gate_flags,
        )?;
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
        let pack_dir = pack_root.join(case.pack_subdir);
        let full = synth_dir.join(case.rel_file);
        let size_bytes = fs::metadata(&full)
            .map_err(|err| format!("missing synthetic fixture {}: {err}", full.display()))?
            .len();
        let sz_mb = size_bytes as f64 / 1_048_576.0;
        let list_file = tmp_dir.join(format!("edge_stress_{idx}.list"));

        match run_pack_case(
            binary,
            case.mode,
            &pack_dir,
            synth_dir,
            case.rel_file,
            &list_file,
            timeout,
        )? {
            Err(tag) if tag == "TIMEOUT" => {
                println!(
                    "| {} | {} | {sz_mb:.2} | — | **TIMEOUT >{timeout_secs}s** | — | — | — | — | — | — | **TIMEOUT** |",
                    case.label, case.mode
                );
                gate_flags.push(format!(
                    "TIMEOUT: stress/{} ({}) exceeded {timeout_secs}s",
                    case.label, case.mode
                ));
            }
            Err(tag) => {
                println!(
                    "| {} | {} | {sz_mb:.2} | — | **{tag}** | — | — | — | — | — | — | **ERR** |",
                    case.label, case.mode
                );
                gate_flags.push(format!(
                    "ERR: stress/{} ({}) failed ({tag})",
                    case.label, case.mode
                ));
            }
            Ok(m) => {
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
                    gate_flags.push(format!(
                        "ERR: stress/{} ({}) loaded 0 rules",
                        case.label, case.mode
                    ));
                }
                if m.tally_evaluated == 0 {
                    gate_flags.push(format!(
                        "ERR: stress/{} ({}) evaluated 0 files",
                        case.label, case.mode
                    ));
                }
                if m.tally_refused_files > 0 {
                    gate_flags.push(format!(
                        "ERR: stress/{} ({}) refused {} file(s): {:?}",
                        case.label, case.mode, m.tally_refused_files, m.refused_error
                    ));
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
        let pack_dir = pack_root.join(case.pack_subdir);
        let n_small = scaled(case.n_small, scale);
        let n_large = scaled(case.n_large, scale);
        let full_4x = synth_dir.join(case.rel_4x);
        let size_4x = fs::metadata(&full_4x)
            .map_err(|err| format!("missing linearity fixture {}: {err}", full_4x.display()))?
            .len();
        let sz4_mb = size_4x as f64 / 1_048_576.0;
        let list_1x = tmp_dir.join(format!("edge_lin_{}_1x.list", case.shape));
        let list_4x = tmp_dir.join(format!("edge_lin_{}_4x.list", case.shape));

        let res1 = run_pack_case(
            binary,
            case.mode,
            &pack_dir,
            synth_dir,
            case.rel_1x,
            &list_1x,
            timeout,
        )?;
        let res4 = run_pack_case(
            binary,
            case.mode,
            &pack_dir,
            synth_dir,
            case.rel_4x,
            &list_4x,
            timeout,
        )?;

        match (res1, res4) {
            (Ok(m1), Ok(m4)) => {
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
                    gate_flags.push(format!(
                        "ERR: linearity/{} ({}) 1x workload invalid (rules={}, eval={}, refused={})",
                        case.shape,
                        case.mode,
                        m1.rules_loaded,
                        m1.tally_evaluated,
                        m1.tally_refused_files
                    ));
                }
                if invalid_4x {
                    gate_flags.push(format!(
                        "ERR: linearity/{} ({}) 4x workload invalid (rules={}, eval={}, refused={})",
                        case.shape,
                        case.mode,
                        m4.rules_loaded,
                        m4.tally_evaluated,
                        m4.tally_refused_files
                    ));
                }
                if non_linear {
                    gate_flags.push(format!(
                        "NON-LINEAR: linearity/{} ({}) t({n_small})={t1:.1}ms, t({n_large})={t4:.1}ms, ratio={ratio:.2}x > {LINEARITY_MAX_RATIO:.1}x",
                        case.shape, case.mode
                    ));
                }
            }
            (r1, r4) => {
                let timed_out = matches!(&r1, Err(e) if e == "TIMEOUT")
                    || matches!(&r4, Err(e) if e == "TIMEOUT");
                let s1 = match &r1 {
                    Ok(_) => String::from("ok"),
                    Err(e) if e == "TIMEOUT" => String::from("**TIMEOUT**"),
                    Err(e) => e.clone(),
                };
                let s4 = match &r4 {
                    Ok(_) => String::from("ok"),
                    Err(e) if e == "TIMEOUT" => format!("**TIMEOUT >{timeout_secs}s**"),
                    Err(e) => e.clone(),
                };
                if timed_out {
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {s1} | {s4} | — | — | — | — | — | — | **TIMEOUT** |",
                        case.shape, case.mode
                    );
                    gate_flags.push(format!(
                        "TIMEOUT: linearity/{} ({}) exceeded {timeout_secs}s",
                        case.shape, case.mode
                    ));
                } else {
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {s1} | {s4} | — | — | — | — | — | — | **ERR** |",
                        case.shape, case.mode
                    );
                    gate_flags.push(format!(
                        "ERR: linearity/{} ({}) failed (1x={s1}, 4x={s4})",
                        case.shape, case.mode
                    ));
                }
            }
        }
    }

    // Part 2b: Targeted Regression Linearity Gates (D vs 4D, M vs 4M, N vs 4N comment-audit)
    // and Part 3: Rule-Count (R vs 4R) DispatchTrie Scaling Gate.
    run_targeted_scaling_gates(scale, &mut gate_flags)?;

    Ok(gate_flags)
}

fn compile_inline_rules<W: SyntaxTreeProviderServicePort + PolicyServicePort>(
    worker: &W,
    language_name: &str,
    queries: &[String],
    library: pattern::types::PatternLibrary,
) -> Result<DirectProgram, String> {
    let vocab = structural::vocabulary(worker, LanguageName::from(language_name.to_owned()));
    let planner = ryo_plan::factory::new(
        ryo_ryoql::factory::new(
            ryo_ryoql::query_tokens::factory::new(InstrumentsOff),
            library,
            InstrumentsOff,
        ),
        InstrumentsOff,
    );
    let node_kinds = worker.grammar().node_kinds;
    let capabilities = worker.capabilities();
    let mut plans = Vec::with_capacity(queries.len());
    for (idx, query) in queries.iter().enumerate() {
        let plan = planner
            .lower_with_capabilities(query.as_str().into(), &vocab, node_kinds, capabilities)
            .map_err(|err| format!("{language_name}/rule_{idx}: lower error: {err:?}"))?;
        plans.push(plan);
    }
    structural::direct_compiler(InstrumentsOff)
        .compile_with_capabilities(&vocab.grammar, capabilities, &plans)
        .map_err(|err| format!("{language_name}: compile error: {err:?}"))
}

fn median_f64(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

fn file_ctx(path: &str) -> FileContext<'_> {
    FileContext {
        path: path.into(),
        executable: ryo_language::Flag::Lowered,
        module: "".into(),
        readable: ryo_language::Flag::Raised,
    }
}

struct PairMeasurement {
    t_a_ms: f64,
    t_b_ms: f64,
    hits_a: usize,
    hits_b: usize,
    alloc_count_b: u64,
    alloc_bytes_b: u64,
}

struct PairCase<'a> {
    program: &'a DirectProgram,
    file: &'a str,
    bytes: &'a [u8],
}

/// Compute canonical `(raw_count, dedup_count, sha256_all, sha256_dedup)` over `DirectHit`s so
/// swapping one finding for a duplicate of another (same vector length) fails immediately.
fn canonical_hits_digest(
    hits: &[ryo_operators::direct_match::schema::DirectHit],
) -> (usize, usize, String, String) {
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
    (
        hits.len(),
        dedup_count,
        format!("{:x}", all_hasher.finalize()),
        format!("{:x}", dedup_hasher.finalize()),
    )
}

fn verify_hits_digest(
    file: &str,
    label: &str,
    actual: &[ryo_operators::direct_match::schema::DirectHit],
    expected: &(usize, usize, String, String),
) -> Result<(), String> {
    let got = canonical_hits_digest(actual);
    if &got != expected {
        return Err(format!(
            "{file}: {label} canonical finding digest mismatch: got (len={}, dedup={}, all={}, dedup_sha={}) expected (len={}, dedup={}, all={}, dedup_sha={})",
            got.0,
            got.1,
            &got.2[..16],
            &got.3[..16],
            expected.0,
            expected.1,
            &expected.2[..16],
            &expected.3[..16],
        ));
    }
    Ok(())
}

/// Measure interleaved `(small, large)` execution batches in milliseconds using median-of-3
/// batches to eliminate thermal/scheduling noise while enforcing empirical linearity,
/// plus exclusive single-execution allocation count and bytes for the `4x` workload.
fn measure_interleaved_pair<W: SyntaxTreeProviderServicePort + PolicyServicePort>(
    worker: &W,
    case_a: PairCase<'_>,
    case_b: PairCase<'_>,
    iters_per_batch: usize,
) -> Result<PairMeasurement, String> {
    let mut exec = structural::direct_executor(worker, worker, InstrumentsOff);
    let warmup_hits_a = exec
        .execute(case_a.program, file_ctx(case_a.file), case_a.bytes.into())
        .map_err(|err| format!("{}: warmup failed: {err:?}", case_a.file))?;
    let digest_a = canonical_hits_digest(&warmup_hits_a);
    let hits_a = digest_a.0;
    drop(warmup_hits_a);

    let warmup_hits_b = exec
        .execute(case_b.program, file_ctx(case_b.file), case_b.bytes.into())
        .map_err(|err| format!("{}: warmup failed: {err:?}", case_b.file))?;
    let digest_b = canonical_hits_digest(&warmup_hits_b);
    let hits_b = digest_b.0;
    drop(warmup_hits_b);

    let (alloc_count_b, alloc_bytes_b) = {
        let _guard = AllocTrackingGuard::enable();
        let (c0, b0) = exclusive::thread_alloc_totals();
        let alloc_hits_b = std::hint::black_box(
            exec.execute(case_b.program, file_ctx(case_b.file), case_b.bytes.into())
                .map_err(|err| format!("{}: alloc probe failed: {err:?}", case_b.file))?,
        );
        let (c1, b1) = exclusive::thread_alloc_totals();
        verify_hits_digest(case_b.file, "alloc probe", &alloc_hits_b, &digest_b)?;
        (c1.wrapping_sub(c0), b1.wrapping_sub(b0))
    };

    let mut samples_a = Vec::with_capacity(3);
    let mut samples_b = Vec::with_capacity(3);
    for batch_idx in 0..3 {
        let mut batch_hits_a = Vec::with_capacity(iters_per_batch);
        let t0 = Instant::now();
        for _ in 0..iters_per_batch {
            let timed_hits_a = std::hint::black_box(
                exec.execute(case_a.program, file_ctx(case_a.file), case_a.bytes.into())
                    .map_err(|err| format!("{}: execute failed: {err:?}", case_a.file))?,
            );
            batch_hits_a.push(timed_hits_a);
        }
        samples_a.push(t0.elapsed().as_secs_f64() * 1_000.0);
        for (iter_idx, timed_hits_a) in batch_hits_a.iter().enumerate() {
            verify_hits_digest(
                case_a.file,
                &format!("timed batch {batch_idx} iter {iter_idx}"),
                timed_hits_a,
                &digest_a,
            )?;
        }
        drop(batch_hits_a);

        let mut batch_hits_b = Vec::with_capacity(iters_per_batch);
        let t1 = Instant::now();
        for _ in 0..iters_per_batch {
            let timed_hits_b = std::hint::black_box(
                exec.execute(case_b.program, file_ctx(case_b.file), case_b.bytes.into())
                    .map_err(|err| format!("{}: execute failed: {err:?}", case_b.file))?,
            );
            batch_hits_b.push(timed_hits_b);
        }
        samples_b.push(t1.elapsed().as_secs_f64() * 1_000.0);
        for (iter_idx, timed_hits_b) in batch_hits_b.iter().enumerate() {
            verify_hits_digest(
                case_b.file,
                &format!("timed batch {batch_idx} iter {iter_idx}"),
                timed_hits_b,
                &digest_b,
            )?;
        }
        drop(batch_hits_b);
    }

    Ok(PairMeasurement {
        t_a_ms: median_f64(samples_a),
        t_b_ms: median_f64(samples_b),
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

    let worker = ryo_yaml::factory::new(InstrumentsOff);
    let queries = vec![String::from(
        "match s: \"flow-sequence\" {\n    ancestor document\n};\nemit s;\n",
    )];
    let program = compile_inline_rules(
        &worker,
        "yaml",
        &queries,
        pattern::types::PatternLibrary::empty(),
    )?;

    let m = measure_interleaved_pair(
        &worker,
        PairCase {
            program: &program,
            file: "deep_1x.yaml",
            bytes: src_small.as_bytes(),
        },
        PairCase {
            program: &program,
            file: "deep_4x.yaml",
            bytes: src_large.as_bytes(),
        },
        10,
    )?;
    if m.hits_a != d_small || m.hits_b != d_large {
        return Err(format!(
            "yaml_deep_ancestor expected ({d_small}, {d_large}) hits, got ({}, {})",
            m.hits_a, m.hits_b
        ));
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    Ok(TargetedLinearityResult {
        name: "yaml_deep_ancestor",
        mode: "yaml",
        scale_desc: format!("D={d_small} -> {d_large}"),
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
    let queries = vec![
        format!("match n: name where n.static_name = \"{long_needle}\";\nemit n;\n"),
        String::from("match n: name where n.static_name = \"absent_sibling_zzzzzz\";\nemit n;\n"),
    ];
    let worker = ryo_python::factory::new(
        InstrumentsOff,
        PythonSettings::new(PythonTargetVersion::Py312),
    );
    let program = compile_inline_rules(
        &worker,
        "python",
        &queries,
        pattern::types::PatternLibrary::empty(),
    )?;
    if program.profile.screened_clauses.0 < 2 {
        return Err(format!(
            "py_overlap_screen expected >= 2 screened clauses, got {}",
            program.profile.screened_clauses.0
        ));
    }

    let m = measure_interleaved_pair(
        &worker,
        PairCase {
            program: &program,
            file: "overlap_1x.py",
            bytes: src_small.as_bytes(),
        },
        PairCase {
            program: &program,
            file: "overlap_4x.py",
            bytes: src_large.as_bytes(),
        },
        25,
    )?;
    if m.hits_a != 0 || m.hits_b != 0 {
        return Err(format!(
            "py_overlap_screen expected (0, 0) hits, got ({}, {})",
            m.hits_a, m.hits_b
        ));
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    Ok(TargetedLinearityResult {
        name: "py_overlap_screen",
        mode: "python",
        scale_desc: format!("M={m_small} -> {m_large}"),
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
            let _ = writeln!(&mut s, "import x_{i}  # noqa: E501");
        }
        s
    };
    let src_small = make_py(n_small);
    let src_large = make_py(n_large);

    let pack = canonical_pack_dir("python", "ruff");
    let mut library = pattern::types::PatternLibrary::empty();
    for (key, rel) in module_paths(&pack, None, Some("python/ruff"))? {
        let file = pack.join(rel);
        if file.is_file() {
            let body = fs::read_to_string(&file)
                .map_err(|err| format!("read {}: {err}", file.display()))?;
            library.0.insert(key.into(), body.into());
        }
    }
    let f401 = fs::read_to_string(pack.join("rules/F401/query.ryoql"))
        .map_err(|err| format!("read F401: {err}"))?;
    let ruf100 = fs::read_to_string(pack.join("rules/RUF100/query.ryoql"))
        .map_err(|err| format!("read RUF100: {err}"))?;

    let worker = ryo_python::factory::new(
        InstrumentsOff,
        PythonSettings::new(PythonTargetVersion::Py312),
    );
    let program = compile_inline_rules(&worker, "python", &[f401, ruf100], library)?;

    let m = measure_interleaved_pair(
        &worker,
        PairCase {
            program: &program,
            file: "ruf100_1x.py",
            bytes: src_small.as_bytes(),
        },
        PairCase {
            program: &program,
            file: "ruf100_4x.py",
            bytes: src_large.as_bytes(),
        },
        2,
    )?;
    if m.hits_a < n_small * 2 || m.hits_b < n_large * 2 {
        return Err(format!(
            "py_ruf100_audit expected >= ({}, {}) F401+RUF100 hits, got ({}, {})",
            n_small * 2,
            n_large * 2,
            m.hits_a,
            m.hits_b
        ));
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    Ok(TargetedLinearityResult {
        name: "py_ruf100_audit",
        mode: "python (F401+RUF100)",
        scale_desc: format!("N={n_small} -> {n_large}"),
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
            let _ = writeln!(&mut src, "target_{i:02}(1, 2)");
        } else {
            let _ = writeln!(&mut src, "miss_{i:03}(1, 2)");
        }
    }

    let make_rules = |count: usize| -> Vec<String> {
        (0..count)
            .map(|i| {
                format!(
                    "match c: call {{\n    func: f: name where f.static_name = \"target_{i:02}\"\n}};\nemit c;\n"
                )
            })
            .collect()
    };

    let worker = ryo_python::factory::new(
        InstrumentsOff,
        PythonSettings::new(PythonTargetVersion::Py312),
    );
    let prog_small = compile_inline_rules(
        &worker,
        "python",
        &make_rules(r_small),
        pattern::types::PatternLibrary::empty(),
    )?;
    let prog_large = compile_inline_rules(
        &worker,
        "python",
        &make_rules(r_large),
        pattern::types::PatternLibrary::empty(),
    )?;
    if prog_small.profile.rules.0 != r_small || prog_large.profile.rules.0 != r_large {
        return Err(format!(
            "py_rule_count_scaling loaded ({}, {}) rules, expected ({r_small}, {r_large})",
            prog_small.profile.rules.0, prog_large.profile.rules.0
        ));
    }

    // Confirm AST node count via ExecutionProfile.
    let mut prof = ExecutionProfile::from(&prog_large);
    {
        let mut exec = structural::direct_executor(&worker, &worker, InstrumentsOff);
        let _ = exec
            .execute_profiled(
                &prog_large,
                file_ctx("rule_scale.py"),
                src.as_bytes().into(),
                &mut prof,
            )
            .map_err(|err| format!("rule_scale profile failed: {err:?}"))?;
    }
    let nodes_visited = prof.nodes_visited.0;
    if nodes_visited == 0 {
        return Err(String::from("py_rule_count_scaling visited 0 AST nodes"));
    }

    let m = measure_interleaved_pair(
        &worker,
        PairCase {
            program: &prog_small,
            file: "rule_scale_5r.py",
            bytes: src.as_bytes(),
        },
        PairCase {
            program: &prog_large,
            file: "rule_scale_20r.py",
            bytes: src.as_bytes(),
        },
        50,
    )?;
    if m.hits_a == 0 || m.hits_b == 0 || m.hits_a != r_small || m.hits_b != r_large {
        return Err(format!(
            "py_rule_scaling expected non-zero ({r_small}, {r_large}) hits, got ({}, {})",
            m.hits_a, m.hits_b
        ));
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    Ok((
        TargetedLinearityResult {
            name: "py_rule_count_scaling",
            mode: "python (DispatchTrie discriminated)",
            scale_desc: format!("R={r_small} -> {r_large} (nodes={nodes_visited})"),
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
        let _ = writeln!(&mut src, "call_{i:03}(1, 2)");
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
    let prog_small = compile_inline_rules(
        &worker,
        "python",
        &make_rules(r_small),
        pattern::types::PatternLibrary::empty(),
    )?;
    let prog_large = compile_inline_rules(
        &worker,
        "python",
        &make_rules(r_large),
        pattern::types::PatternLibrary::empty(),
    )?;
    if prog_small.profile.rules.0 != r_small || prog_large.profile.rules.0 != r_large {
        return Err(format!(
            "py_shared_root_dispatch loaded ({}, {}) rules, expected ({r_small}, {r_large})",
            prog_small.profile.rules.0, prog_large.profile.rules.0
        ));
    }

    let mut prof_small = ExecutionProfile::from(&prog_small);
    let mut prof_large = ExecutionProfile::from(&prog_large);
    {
        let mut exec = structural::direct_executor(&worker, &worker, InstrumentsOff);
        let hits_s = exec
            .execute_profiled(
                &prog_small,
                file_ctx("shared_root_5r.py"),
                src.as_bytes().into(),
                &mut prof_small,
            )
            .map_err(|err| format!("shared_root_5r profile failed: {err:?}"))?;
        let hits_l = exec
            .execute_profiled(
                &prog_large,
                file_ctx("shared_root_20r.py"),
                src.as_bytes().into(),
                &mut prof_large,
            )
            .map_err(|err| format!("shared_root_20r profile failed: {err:?}"))?;
        if hits_s.len() != total_calls * r_small || hits_l.len() != total_calls * r_large {
            return Err(format!(
                "py_shared_root_dispatch profile expected ({}, {}) hits, got ({}, {})",
                total_calls * r_small,
                total_calls * r_large,
                hits_s.len(),
                hits_l.len()
            ));
        }
    }
    let nodes_visited = prof_large.nodes_visited.0;
    if nodes_visited == 0 || prof_small.nodes_visited.0 != nodes_visited {
        return Err(format!(
            "py_shared_root_dispatch nodes_visited mismatch: 5r={} 20r={nodes_visited}",
            prof_small.nodes_visited.0
        ));
    }
    if prof_small.anchor_dispatches.0 == 0
        || prof_large.anchor_dispatches.0 != prof_small.anchor_dispatches.0 * 4
    {
        return Err(format!(
            "py_shared_root_dispatch anchor_dispatches expected exact 4x scaling: 5r={} 20r={}",
            prof_small.anchor_dispatches.0, prof_large.anchor_dispatches.0
        ));
    }

    let m = measure_interleaved_pair(
        &worker,
        PairCase {
            program: &prog_small,
            file: "shared_root_5r.py",
            bytes: src.as_bytes(),
        },
        PairCase {
            program: &prog_large,
            file: "shared_root_20r.py",
            bytes: src.as_bytes(),
        },
        20,
    )?;
    if m.hits_a != total_calls * r_small || m.hits_b != total_calls * r_large {
        return Err(format!(
            "py_shared_root_dispatch expected ({}, {}) hits, got ({}, {})",
            total_calls * r_small,
            total_calls * r_large,
            m.hits_a,
            m.hits_b
        ));
    }
    let ratio = if m.t_a_ms > 0.0 {
        m.t_b_ms / m.t_a_ms
    } else {
        0.0
    };
    Ok((
        TargetedLinearityResult {
            name: "py_shared_root_dispatch",
            mode: "python (shared-kind indistinguishable)",
            scale_desc: format!(
                "R={r_small} -> {r_large} (nodes={nodes_visited}, dispatches={}->{})",
                prof_small.anchor_dispatches.0, prof_large.anchor_dispatches.0
            ),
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

fn run_targeted_scaling_gates(scale: f64, gate_flags: &mut Vec<String>) -> Result<(), String> {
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
                    gate_flags.push(format!(
                        "NON-LINEAR: targeted/{} ({}) {} t1={:.2}ms, t4={:.2}ms, ratio={:.2}x > {:.1}x",
                        r.name, r.mode, r.scale_desc, r.t_small_ms, r.t_large_ms, r.ratio, r.max_ratio
                    ));
                }
            }
            Err(err) => {
                println!("| targeted | — | — | — | — | — | — | — | — | — | **ERR** |");
                gate_flags.push(format!("ERR: targeted scaling gate failed: {err}"));
            }
        }
    }
    Ok(())
}

/// Entry point for `e2e-shootout edge-gate`.
pub(crate) fn run_edge_gate(args: &[String]) -> Result<(), String> {
    let cli = parse_edge_gate_cli(args)?;
    let binary: PathBuf =
        env::current_exe().map_err(|err| format!("failed to locate current_exe: {err}"))?;
    let tmp_dir = tempfile::tempdir().map_err(|err| format!("failed to create tempdir: {err}"))?;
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
            Err(format!(
                "Engine-edge gate enforcement failed ({} violation(s)).",
                gate_flags.len()
            ))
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
        use ryo_language::{KindBits, Offset};
        use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};

        let make_hit = |rule: usize, start: u32, end: u32| DirectHit {
            rule: RuleOrdinal(rule),
            id: NodeIdentity {
                start: Offset::from(start),
                end: Offset::from(end),
                kind: KindBits::from(1_u16),
            },
            start: Offset::from(start),
            end: Offset::from(end),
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
