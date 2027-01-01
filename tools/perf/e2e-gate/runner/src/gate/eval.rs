//! Public benchmark repository checkout and per-target E2E parity/determinism evaluation.

use super::compare::{
    check_publication_digest, compare_finding_slices, compare_oracle, compare_publications,
    discover_expected_workload_files, load_expected_oxlint_refused_files,
    parse_canonical_dump_lines, pick_incremental_file, pick_inventory_incremental_file,
    read_publication, snapshot_warm_caches,
};
use super::oxlint::{WorkloadInventoryItem, generate_oxlint_oracle};
use super::ruff::{RuffOracleInputs, extend_ruff_oracle};
use super::{
    ChildRun, GateRow, IncrementalMeta, TargetConfig, build_base_args, format_error, parse_summary,
    read_bounded_string, resolve_repo_path, sha256_bytes_hex,
};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

// ---------------------------------------------------------------------------
// Per-target evaluation
// ---------------------------------------------------------------------------

pub(super) struct GateRun<'a> {
    pub(super) binary: &'a Path,
    pub(super) gate_dir: &'a Path,
    pub(super) evidence_root: Option<&'a Path>,
    pub(super) targets_cache: &'a Path,
    pub(super) py_pack: &'a Path,
    pub(super) rs_pack: &'a Path,
    pub(super) ts_pack: &'a Path,
    pub(super) workers: usize,
    pub(super) include_1w: bool,
    pub(super) include_incremental: bool,
    pub(super) incremental_scope: &'a str,
    pub(super) work_dir: &'a Path,
    pub(super) multiworker_wall_scale: f64,
    pub(super) single_wall_scale: f64,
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
pub(super) fn evaluate_target(
    name: &str,
    cfg: &TargetConfig,
    run: &GateRun<'_>,
    run_child: impl FnMut(&Path, &[String]) -> Result<ChildRun, String>,
) -> Result<(Vec<GateRow>, Vec<String>), String> {
    run.evaluate_target(name, cfg, run_child)
}
