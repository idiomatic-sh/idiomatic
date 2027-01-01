//! Multi-worker and warm-cache checks.
use super::fixtures::write_fixture;
use super::{
    ChildOutcome, TortureChildMetrics, parse_child_metrics, run_child_with_timeout, scaled,
};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

const PARALLEL_MAX_WALL_RATIO: f64 = 0.85;
const PARALLEL_MAX_RSS_RATIO: f64 = 3.0;
const WARM_CACHE_MIN_SPEEDUP: f64 = 2.5;
const WARM_CACHE_FAST_FLOOR_MS: f64 = 250.0;
const SCRATCH_RETAIN_CAP: usize = 512 * 1024;

struct CorpusScratch {
    body: String,
}

impl CorpusScratch {
    fn with_capacity(cap: usize) -> Self {
        Self {
            body: String::with_capacity(cap),
        }
    }

    fn fill_py_module(&mut self, seed: usize, blocks: usize) -> &str {
        self.body.clear();
        if self.body.capacity() > SCRATCH_RETAIN_CAP {
            self.body.shrink_to(SCRATCH_RETAIN_CAP);
        }
        writeln!(&mut self.body, "import os as unused_mod_{seed}").unwrap_or(());
        for b in 0..blocks {
            writeln!(
                &mut self.body,
                "def fn_{seed}_{b}(obj, val):\n\
                 \x20   table = {{'k0': {b}, 'k1': val, 'k2': ({b}, {next})}}\n\
                 \x20   acc = obj.alpha_{m1}.beta_{m2}(val, table['k0'])\n\
                 \x20   if val == {b}:\n\
                 \x20       return acc + {b}\n\
                 \x20   elif val > {b}:\n\
                 \x20       return acc + val\n\
                 \x20   return acc\n",
                next = b + 1,
                m1 = (seed + b) % 16,
                m2 = (seed + b) % 8
            )
            .unwrap_or(());
        }
        &self.body
    }

    fn fill_hit_storm(&mut self, fidx: usize, imports_per_file: usize) -> &str {
        self.body.clear();
        if self.body.capacity() > SCRATCH_RETAIN_CAP {
            self.body.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for i in 0..imports_per_file {
            writeln!(&mut self.body, "import os as os_{fidx}_{i}").unwrap_or(());
        }
        &self.body
    }
}

fn io_err_msg(action: &str, path: &Path, err: &std::io::Error) -> String {
    let mut msg = String::with_capacity(action.len() + 64);
    write!(&mut msg, "{action} {}: {err}", path.display()).unwrap_or(());
    msg
}

pub(super) fn generate_mixed_parallel_python_corpus(
    dir: &Path,
    scale: f64,
) -> Result<Vec<String>, String> {
    fs::create_dir_all(dir).map_err(|err| io_err_msg("failed to create", dir, &err))?;
    let large_blocks = scaled(900, scale).max(20);
    let small_blocks = scaled(22, scale).max(2);
    let mut scratch = CorpusScratch::with_capacity(large_blocks * 256);
    let mut names = String::with_capacity(64 * 16);

    // 4 × ~200 KB large files
    for idx in 0..4_usize {
        let start = names.len();
        write!(&mut names, "large_{idx}.py").unwrap_or(());
        let rel = &names[start..];
        let body = scratch.fill_py_module(idx, large_blocks);
        write_fixture(dir, rel, body)?;
        names.push('\n');
    }
    // 60 × ~5 KB small files
    for idx in 0..60_usize {
        let start = names.len();
        write!(&mut names, "small_{idx:02}.py").unwrap_or(());
        let rel = &names[start..];
        let body = scratch.fill_py_module(100 + idx, small_blocks);
        write_fixture(dir, rel, body)?;
        names.push('\n');
    }
    Ok(names.lines().map(str::to_owned).collect())
}

fn run_multi_file_case(
    binary: &Path,
    mode: &str,
    repo_root: &Path,
    list_file: &Path,
    workers: usize,
    cache_dir: Option<&Path>,
    timeout: Duration,
) -> Result<Result<TortureChildMetrics, String>, String> {
    let mut args = vec![
        String::from("--mode"),
        mode.to_owned(),
        String::from("--repo-root"),
        repo_root.display().to_string(),
        String::from("--files-list"),
        list_file.display().to_string(),
        String::from("--workers"),
        workers.to_string(),
        String::from("--profile-stages"),
    ];
    if let Some(dir) = cache_dir {
        args.push(String::from("--cache-dir"));
        args.push(dir.display().to_string());
    }
    match run_child_with_timeout(binary, &args, timeout)? {
        ChildOutcome::TimedOut => Ok(Err(String::from("TIMEOUT"))),
        ChildOutcome::Finished { rc, stdout, .. } => {
            if rc != 0 {
                let mut err_msg = String::with_capacity(16);
                write!(&mut err_msg, "ERR:{rc}").unwrap_or(());
                return Ok(Err(err_msg));
            }
            match parse_child_metrics(&stdout) {
                Ok(metrics) => Ok(Ok(metrics)),
                Err(err) => {
                    let mut err_msg = String::with_capacity(4 + err.len());
                    err_msg.push_str("ERR:");
                    err_msg.push_str(&err);
                    Ok(Err(err_msg))
                }
            }
        }
    }
}

pub(super) fn run_parallel_scaling_gate(
    binary: &Path,
    tmp_dir: &Path,
    scale: f64,
    timeout: Duration,
    gate_flags: &mut Vec<String>,
) -> Result<(), String> {
    let corpus_dir = tmp_dir.join("parallel_corpus");
    let files = generate_mixed_parallel_python_corpus(&corpus_dir, scale)?;
    let list_file = tmp_dir.join("parallel_corpus.list");
    let mut list_content = String::with_capacity(files.len() * 16);
    for f in &files {
        writeln!(&mut list_content, "{f}").unwrap_or(());
    }
    fs::write(&list_file, list_content)
        .map_err(|err| io_err_msg("failed to write", &list_file, &err))?;

    let avail = thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    let par_workers = avail.clamp(1, 8);

    println!("### Part 4: Multi-Worker Parallel Speedup & Peak RSS Gate");
    println!();
    println!(
        "| Config | Files | Eval | Run (ms) | Speedup | Allocs | Alloc (KB) | RSS (MB) | RSS Ratio | Hits | Parity | Status |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|");

    let r1 = run_multi_file_case(binary, "python", &corpus_dir, &list_file, 1, None, timeout)?;
    let rp = run_multi_file_case(
        binary,
        "python",
        &corpus_dir,
        &list_file,
        par_workers,
        None,
        timeout,
    )?;

    match (r1, rp) {
        (Ok(m1), Ok(mp)) => {
            let t1 = m1.run_ms();
            let tp = mp.run_ms();
            let speedup = if tp > 0.0 { t1 / tp } else { 0.0 };
            let rss_ratio = if m1.peak_rss_mb > 0.0 {
                mp.peak_rss_mb / m1.peak_rss_mb
            } else {
                0.0
            };
            let parity_ok = !m1.sha256_dedup.is_empty() && m1.sha256_dedup == mp.sha256_dedup;
            let invalid = m1.rules_loaded == 0
                || mp.rules_loaded == 0
                || m1.tally_evaluated != files.len()
                || mp.tally_evaluated != files.len()
                || m1.tally_refused_files > 0
                || mp.tally_refused_files > 0;
            let speedup_fail = avail >= 4 && par_workers >= 2 && tp > t1 * PARALLEL_MAX_WALL_RATIO;
            let rss_fail = mp.peak_rss_mb > m1.peak_rss_mb * PARALLEL_MAX_RSS_RATIO;
            let status = if invalid {
                "**ERR**"
            } else if !parity_ok {
                "**PARITY**"
            } else if speedup_fail {
                "**SLOW_PARALLEL**"
            } else if rss_fail {
                "**HIGH_PAR_RSS**"
            } else {
                "OK"
            };
            println!(
                "| 1w | {} | {} | {t1:.1} | 1.00x | {} | {:.1} | {:.1} | 1.00x | {} | base | OK |",
                files.len(),
                m1.tally_evaluated,
                m1.total_alloc_count,
                m1.alloc_kb(),
                m1.peak_rss_mb,
                m1.canonical_dedup_findings
            );
            println!(
                "| {par_workers}w (cores={avail}) | {} | {} | {tp:.1} | {speedup:.2}x | {} | {:.1} | {:.1} | {rss_ratio:.2}x | {} | {} | {status} |",
                files.len(),
                mp.tally_evaluated,
                mp.total_alloc_count,
                mp.alloc_kb(),
                mp.peak_rss_mb,
                mp.canonical_dedup_findings,
                if parity_ok { "exact" } else { "MISMATCH" }
            );
            if invalid {
                let mut flag = String::with_capacity(96);
                write!(
                    &mut flag,
                    "ERR: parallel gate invalid run (1w eval={}, {par_workers}w eval={}, expected={})",
                    m1.tally_evaluated,
                    mp.tally_evaluated,
                    files.len()
                ).unwrap_or(());
                gate_flags.push(flag);
            }
            if !parity_ok {
                let mut flag = String::with_capacity(128);
                write!(
                    &mut flag,
                    "PARALLEL_PARITY: 1w sha256_dedup={} != {par_workers}w sha256_dedup={}",
                    m1.sha256_dedup, mp.sha256_dedup
                )
                .unwrap_or(());
                gate_flags.push(flag);
            }
            if speedup_fail {
                let mut flag = String::with_capacity(128);
                write!(
                    &mut flag,
                    "PARALLEL_SPEEDUP: {par_workers}w wall {tp:.1}ms > 1w {t1:.1}ms * {PARALLEL_MAX_WALL_RATIO:.2} (speedup={speedup:.2}x, cores={avail})"
                ).unwrap_or(());
                gate_flags.push(flag);
            }
            if rss_fail {
                let mut flag = String::with_capacity(128);
                write!(
                    &mut flag,
                    "PARALLEL_RSS: {par_workers}w RSS {:.1}MB > 1w {:.1}MB * {PARALLEL_MAX_RSS_RATIO:.1} (ratio={rss_ratio:.2}x)",
                    mp.peak_rss_mb, m1.peak_rss_mb
                ).unwrap_or(());
                gate_flags.push(flag);
            }
        }
        (r1, rp) => {
            let s1 = match r1 {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            let sp = match rp {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            println!(
                "| 1w vs {par_workers}w | {} | — | {s1} / {sp} | — | — | — | — | — | — | — | **ERR** |",
                files.len()
            );
            let mut flag = String::with_capacity(64 + s1.len() + sp.len());
            write!(
                &mut flag,
                "ERR: parallel scaling gate failed (1w={s1}, {par_workers}w={sp})"
            )
            .unwrap_or(());
            gate_flags.push(flag);
        }
    }
    Ok(())
}

pub(super) fn generate_high_hit_python_corpus(
    dir: &Path,
    scale: f64,
) -> Result<(Vec<String>, usize), String> {
    fs::create_dir_all(dir).map_err(|err| io_err_msg("failed to create", dir, &err))?;
    let file_count = 25_usize;
    let imports_per_file = scaled(2_000, scale).max(40);
    let mut scratch = CorpusScratch::with_capacity(imports_per_file * 24);
    let mut names = String::with_capacity(file_count * 20);
    for fidx in 0..file_count {
        let start = names.len();
        write!(&mut names, "hit_storm_{fidx:02}.py").unwrap_or(());
        let rel = &names[start..];
        let body = scratch.fill_hit_storm(fidx, imports_per_file);
        write_fixture(dir, rel, body)?;
        names.push('\n');
    }
    Ok((
        names.lines().map(str::to_owned).collect(),
        file_count * imports_per_file,
    ))
}

pub(super) fn run_high_hit_warm_cache_gate(
    binary: &Path,
    tmp_dir: &Path,
    scale: f64,
    timeout: Duration,
    gate_flags: &mut Vec<String>,
) -> Result<(), String> {
    let corpus_dir = tmp_dir.join("warm_cache_corpus");
    let cache_dir = tmp_dir.join("warm_cache_store");
    let (files, expected_hits) = generate_high_hit_python_corpus(&corpus_dir, scale)?;
    let list_file = tmp_dir.join("warm_cache_corpus.list");
    let mut list_content = String::with_capacity(files.len() * 20);
    for f in &files {
        writeln!(&mut list_content, "{f}").unwrap_or(());
    }
    fs::write(&list_file, list_content)
        .map_err(|err| io_err_msg("failed to write", &list_file, &err))?;

    println!("### Part 5: High-Hit Cold vs Warm Cache Force-Multiplier Gate");
    println!();
    println!(
        "| Pass | Files | Replayed | Run (ms) | Speedup | Allocs | Alloc (KB) | RSS (MB) | Hits | Parity | Status |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---|");

    let cold = run_multi_file_case(
        binary,
        "python",
        &corpus_dir,
        &list_file,
        1,
        Some(&cache_dir),
        timeout,
    )?;
    let warm = run_multi_file_case(
        binary,
        "python",
        &corpus_dir,
        &list_file,
        1,
        Some(&cache_dir),
        timeout,
    )?;

    match (cold, warm) {
        (Ok(mc), Ok(mw)) => {
            let expected_files = files.len();
            let tc = mc.run_ms();
            let tw = mw.run_ms();
            let speedup = if tw > 0.0 { tc / tw } else { 0.0 };
            let parity_ok = !mc.sha256_dedup.is_empty() && mc.sha256_dedup == mw.sha256_dedup;
            let hits_ok = mc.canonical_dedup_findings >= expected_hits;
            let ryocache_count = fs::read_dir(&cache_dir)
                .ok()
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext == "ryocache")
                })
                .count();
            let cache_persisted = ryocache_count > 0;
            let replayed_ok = cache_persisted
                && ryocache_count == 1
                && mw.cache_replayed == expected_files
                && mw.tally_evaluated == 0;
            let speed_ok = tw <= tc / WARM_CACHE_MIN_SPEEDUP || tw < WARM_CACHE_FAST_FLOOR_MS;
            let invalid = mc.rules_loaded == 0
                || mw.rules_loaded == 0
                || mc.cache_replayed != 0
                || mc.tally_evaluated != expected_files
                || mc.tally_refused_files != 0
                || mw.tally_refused_files != 0
                || !hits_ok;
            let status = if invalid {
                "**ERR**"
            } else if !parity_ok {
                "**PARITY**"
            } else if !replayed_ok {
                "**NO_REPLAY**"
            } else if !speed_ok {
                "**SLOW_WARM**"
            } else {
                "OK"
            };
            println!(
                "| cold | {} | {} | {tc:.1} | 1.00x | {} | {:.1} | {:.1} | {} | base | OK |",
                expected_files,
                mc.cache_replayed,
                mc.total_alloc_count,
                mc.alloc_kb(),
                mc.peak_rss_mb,
                mc.canonical_dedup_findings
            );
            println!(
                "| warm | {} | {} | {tw:.1} | {speedup:.2}x | {} | {:.1} | {:.1} | {} | {} | {status} |",
                expected_files,
                mw.cache_replayed,
                mw.total_alloc_count,
                mw.alloc_kb(),
                mw.peak_rss_mb,
                mw.canonical_dedup_findings,
                if parity_ok { "exact" } else { "MISMATCH" }
            );
            if invalid {
                let mut flag = String::with_capacity(140);
                write!(
                    &mut flag,
                    "ERR: warm_cache gate invalid run (cold_eval={}/{expected_files}, cold_replayed={}, cold_hits={}, expected>={expected_hits}, refused={}/{})",
                    mc.tally_evaluated,
                    mc.cache_replayed,
                    mc.canonical_dedup_findings,
                    mc.tally_refused_files,
                    mw.tally_refused_files
                ).unwrap_or(());
                gate_flags.push(flag);
            }
            if !parity_ok {
                let mut flag = String::with_capacity(128);
                write!(
                    &mut flag,
                    "WARM_CACHE_PARITY: cold sha256_dedup={} != warm sha256_dedup={}",
                    mc.sha256_dedup, mw.sha256_dedup
                )
                .unwrap_or(());
                gate_flags.push(flag);
            }
            if !replayed_ok {
                let mut flag = String::with_capacity(128);
                write!(
                    &mut flag,
                    "WARM_CACHE_REPLAY: warm pass replayed {} files with {} live evaluated (expected {expected_files} replayed, 0 live)",
                    mw.cache_replayed, mw.tally_evaluated
                ).unwrap_or(());
                gate_flags.push(flag);
            }
            if !speed_ok {
                let mut flag = String::with_capacity(140);
                write!(
                    &mut flag,
                    "WARM_CACHE_SPEEDUP: warm wall {tw:.1}ms > cold {tc:.1}ms / {WARM_CACHE_MIN_SPEEDUP:.1} and >= {WARM_CACHE_FAST_FLOOR_MS:.0}ms (speedup={speedup:.2}x)"
                ).unwrap_or(());
                gate_flags.push(flag);
            }
        }
        (rc, rw) => {
            let sc = match rc {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            let sw = match rw {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            println!(
                "| cold vs warm | {} | — | {sc} / {sw} | — | — | — | — | — | — | **ERR** |",
                files.len()
            );
            let mut flag = String::with_capacity(64 + sc.len() + sw.len());
            write!(
                &mut flag,
                "ERR: warm_cache gate failed (cold={sc}, warm={sw})"
            )
            .unwrap_or(());
            gate_flags.push(flag);
        }
    }
    Ok(())
}
