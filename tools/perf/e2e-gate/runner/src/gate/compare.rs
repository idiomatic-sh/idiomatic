//! Oracle finding-map comparison, publication digest verification, and incremental helpers.

use super::ruff::counter_subtract_borrowed;
use super::{
    MAX_GATE_FILE_BYTES, OracleComparison, TargetConfig, format_error, read_bounded_string,
    sha256_bytes_hex,
};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::Path;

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
