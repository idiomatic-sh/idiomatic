//! SARIF 2.1.0 parsing and ratchet judgement workload builder (500 findings across 50 files).

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::{
    AllocationHarness, accepted_record, build_harness, single_tool_manifest, synthetic_source,
};
use asymptote_core::outbound::digest::factory as digest_factory;
use asymptote_core::outbound::digest::interface::DigestPort as _;
use asymptote_core::outbound::lock::fixtures::fake::LockFake;
use asymptote_core::outbound::lock::interface::LockPort as _;
use asymptote_core::outbound::sources::fixtures::fake::SourcesFake;
use asymptote_core::outbound::tools::fixtures::fake::ToolsFake;
use asymptote_values::domain::manifest::types::Output;
use asymptote_values::domain::operations::types::Operation;
use asymptote_values::domain::violations::types::{Fingerprint, Level, RepoPath, SourceText};

/// Builds a 500-finding SARIF workload across 50 files judged against 400 accepted and 20 resolved lock records.
pub(crate) fn workload() -> Result<AllocationHarness, String> {
    let digest = digest_factory::blake3();
    let lock = LockFake::default();
    let mut source_entries: BTreeMap<RepoPath, SourceText> = BTreeMap::new();
    let mut repo_files = Vec::with_capacity(50_usize);
    let mut results = Vec::with_capacity(500_usize);
    let mut accepted = Vec::with_capacity(420_usize);

    let rules: Vec<serde_json::Value> = (0_usize..10_usize)
        .map(|rule_idx| serde_json::json!({ "id": format!("rule-{rule_idx:02}") }))
        .collect();

    for file_idx in 0_usize..50_usize {
        let path = format!("src/module_{file_idx:02}.rs");
        let text = synthetic_source(file_idx, 12_usize)?;
        let source_text = SourceText(text.into_boxed_str());
        let fingerprints = digest.lines(&source_text);
        let repo_path = RepoPath(path.as_str().into());
        repo_files.push(repo_path.clone());
        drop(source_entries.insert(repo_path, source_text));

        for line_idx in 0_usize..10_usize {
            let rule = format!("rule-{line_idx:02}");
            let is_error = (file_idx + line_idx).is_multiple_of(2_usize);
            let level_word = if is_error { "error" } else { "warning" };
            let level = if is_error {
                Level::Error
            } else {
                Level::Warning
            };
            let line_number = line_idx + 1_usize;
            let message = format!("finding {file_idx:02}:{line_number:02}");
            results.push(serde_json::json!({
                "ruleId": rule,
                "level": level_word,
                "message": { "text": message },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": path },
                        "region": { "startLine": line_number }
                    }
                }]
            }));
            if file_idx < 40_usize
                && let Some(fingerprint) = fingerprints.0.get(line_idx).copied()
            {
                accepted.push(accepted_record(
                    &lock,
                    "lint",
                    &rule,
                    &path,
                    level,
                    fingerprint,
                    &message,
                ));
            }
        }
    }

    for resolved_idx in 0_usize..20_usize {
        let path = format!("src/module_{resolved_idx:02}.rs");
        let offset = u64::try_from(resolved_idx)
            .map_err(|error| format!("resolved index fits in u64: {error}"))?;
        let fingerprint = Fingerprint(0x0000_0000_0001_0000_u64 + offset);
        accepted.push(accepted_record(
            &lock,
            "lint",
            "rule-00",
            &path,
            Level::Warning,
            fingerprint,
            "resolved finding",
        ));
    }

    let sarif_doc = serde_json::json!({
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": { "name": "lint", "rules": rules } },
            "results": results
        }]
    });
    let sarif_json = serde_json::to_string(&sarif_doc)
        .map_err(|error| format!("serialize synthetic SARIF JSON: {error}"))?;

    lock.append(&Operation {
        parents: Vec::new(),
        covers: Vec::new(),
        accepted,
        removed: Vec::new(),
        perf: Vec::new(),
        perf_removed: Vec::new(),
    })
    .map_err(|error| format!("append synthetic SARIF baseline operation: {error}"))?;

    Ok(build_harness(
        single_tool_manifest("lint", Output::Sarif, BTreeMap::new(), BTreeMap::new()),
        ToolsFake::default().answering("lint", 1_i32, &sarif_json),
        SourcesFake {
            files: Mutex::new(source_entries),
            ..SourcesFake::default()
        },
        repo_files,
        lock,
    ))
}
