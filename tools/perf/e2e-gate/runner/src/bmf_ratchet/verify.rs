//! Fail-closed digest, workload expectation, and syntax-tree point verification for BMF ratchets.

use super::fixtures::WorkloadExpectation;
use ryo_sdk::query::{ByteSpan, QueryResult, Span};
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use std::fmt::Write as _;

pub(super) fn format_error(args: std::fmt::Arguments<'_>) -> String {
    let mut out = String::new();
    if out.write_fmt(args).is_err() {
        unreachable!("writing to String cannot fail");
    }
    out
}

/// Canonical finding record serialized in exact alphabetical field order matching `serde_json::json!`.
#[derive(Serialize)]
struct CanonicalFinding<'a> {
    end: u32,
    file: &'a str,
    rule: &'a str,
    start: u32,
}

/// Compute canonical `(dedup_count, sha256_dedup)` over sorted unique canonical JSONL finding lines
/// using the ACTUAL emitted `hit.file` path (failing closed if any hit reports a mismatched path)
/// so duplicate-flooding a single finding or substituting wrong paths fails immediately.
pub(super) fn canonical_findings_dedup_digest(
    expected_file: &str,
    hits: &[QueryResult],
) -> Result<(usize, String), String> {
    let mut arena: Vec<u8> = Vec::with_capacity(hits.len().saturating_mul(96));
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(hits.len());
    let mut err_buf = String::new();
    for hit in hits {
        let actual_file = hit.file.0.as_ref();
        if actual_file != expected_file {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{expected_file}: BMF ratchet hit emitted unexpected file path `{actual_file}`"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
        let (hit_start, hit_end) = match hit.span {
            Span::Range(ByteSpan { start, end }) => (start.0, end.0),
            Span::File => (0_u32, 0_u32),
        };
        let start = arena.len();
        let finding = CanonicalFinding {
            end: hit_end,
            file: actual_file,
            rule: hit.rule.0.as_ref(),
            start: hit_start,
        };
        if let Err(err) = serde_json::to_writer(&mut arena, &finding) {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{expected_file}: serialize finding failed: {err}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
        let end = arena.len();
        ranges.push((start, end));
    }
    ranges.sort_unstable_by(|&(a_s, a_e), &(b_s, b_e)| arena[a_s..a_e].cmp(&arena[b_s..b_e]));
    ranges.dedup_by(|&mut (a_s, a_e), &mut (b_s, b_e)| arena[a_s..a_e] == arena[b_s..b_e]);
    let mut hasher = Sha256::new();
    for &(start, end) in &ranges {
        hasher.update(&arena[start..end]);
        hasher.update(b"\n");
    }
    let mut hex = String::with_capacity(64);
    if write!(&mut hex, "{:x}", hasher.finalize()).is_err() {
        unreachable!("writing to String cannot fail");
    }
    Ok((ranges.len(), hex))
}

pub(super) struct WorkloadObserved<'a> {
    pub(super) file_name: &'a str,
    pub(super) files_evaluated: usize,
    pub(super) rules_compiled: usize,
    pub(super) dedup_hits: usize,
    pub(super) sha256_dedup: &'a str,
    pub(super) nodes_visited: u64,
    pub(super) anchor_dispatches: u64,
}

pub(super) fn verify_workload_expectation(
    obs: &WorkloadObserved<'_>,
    expect: WorkloadExpectation<'_>,
) -> Result<(), String> {
    let file_name = obs.file_name;
    if obs.files_evaluated != expect.expected_files {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet evaluated {} files (expected exact {})",
            obs.files_evaluated, expect.expected_files
        )));
    }
    if obs.rules_compiled != expect.expected_rules {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet compiled {} rules (expected exact {})",
            obs.rules_compiled, expect.expected_rules
        )));
    }
    if obs.dedup_hits != expect.expected_dedup_hits {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet produced {} unique canonical hits (expected exact {}, sha256_dedup={})",
            obs.dedup_hits, expect.expected_dedup_hits, obs.sha256_dedup
        )));
    }
    if obs.sha256_dedup != expect.expected_sha256_dedup {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet canonical finding sha256_dedup mismatch: got {}, expected {}",
            obs.sha256_dedup, expect.expected_sha256_dedup
        )));
    }
    if obs.nodes_visited < expect.min_nodes_visited {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet visited {} AST nodes (expected >= {})",
            obs.nodes_visited, expect.min_nodes_visited
        )));
    }
    if obs.anchor_dispatches < expect.min_anchor_dispatches {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet recorded {} anchor dispatches (expected >= {})",
            obs.anchor_dispatches, expect.min_anchor_dispatches
        )));
    }
    Ok(())
}

/// Fail-closed classification of `::syntax_tree::` instrumentation points across all 14 adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SyntaxTreePointKind {
    Parse,
    Semantic,
    KnownNonWork,
    NonSyntaxTree,
    Unknown,
}

pub(super) fn classify_syntax_tree_point(point: &str) -> SyntaxTreePointKind {
    let Some((prefix, suffix)) = point.rsplit_once('.') else {
        return SyntaxTreePointKind::NonSyntaxTree;
    };
    if prefix.split_once("::syntax_tree::").is_none() {
        return SyntaxTreePointKind::NonSyntaxTree;
    }
    match suffix {
        "parse" => SyntaxTreePointKind::Parse,
        "semantic" | "cfg" | "flow" | "bindings" | "scope" | "qualified" => {
            SyntaxTreePointKind::Semantic
        }
        "storage" | "capabilities" | "identity" | "provider_identity" | "dialect" | "comments"
        | "tokens" | "directives" | "paths" | "pointer" => SyntaxTreePointKind::KnownNonWork,
        _ => SyntaxTreePointKind::Unknown,
    }
}

pub(super) fn verify_stage_instrumentation(
    file_name: &str,
    stage_count: usize,
    parse_calls: u64,
    stage_alloc_count: u64,
    stage_alloc_bytes: u64,
    process_alloc_count: u64,
    process_alloc_bytes: u64,
) -> Result<(), String> {
    if stage_count == 0 {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet recorded 0 instrumented stages (instrumentation disconnected)"
        )));
    }
    if parse_calls == 0 {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet recorded 0 syntax_tree parse calls (provider instrumentation disconnected)"
        )));
    }
    if stage_alloc_count == 0 || stage_alloc_bytes == 0 {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet recorded zero stage allocations (count={stage_alloc_count}, bytes={stage_alloc_bytes}; instrumentation disconnected)"
        )));
    }
    if process_alloc_bytes < stage_alloc_bytes || process_alloc_count < stage_alloc_count {
        return Err(format_error(format_args!(
            "{file_name}: process CountingAlloc delta ({process_alloc_count} allocs, {process_alloc_bytes} bytes) < instrumented stage totals ({stage_alloc_count} allocs, {stage_alloc_bytes} bytes)"
        )));
    }
    Ok(())
}
