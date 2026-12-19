//! Allocations-suite-specific request builder (`tests/allocations/main.rs`).
use super::integration;
use ryo_language::author::types::FilePath;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, ExecutableMode, InlineSource, QueryCorpus, QueryLanguage, QueryProjectScope,
    QuerySourceBody,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Builds a scaling request with `rule_count` rules and `file_count` files for DHAT proofs.
pub(crate) fn scaling_request(
    rule_prefix: &str,
    rule_count: usize,
    file_count: usize,
) -> Result<BatchQueryRequest, String> {
    let query = integration::make_query(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    )
    .map_err(|err| format!("scaling query parses: {err:?}"))?;
    let mut rules = BTreeMap::new();
    for rule_idx in 0_usize..rule_count {
        let id = integration::rule_id(&format!("{rule_prefix}_{rule_idx:02}"))
            .map_err(|err| format!("valid rule id: {err:?}"))?;
        let _prev = rules.insert(id, integration::named_query(query.clone()));
    }
    let sources = (0_usize..file_count)
        .map(|file_idx| InlineSource {
            path: FilePath::from(format!("dir_{rule_prefix}/file_{file_idx:03}.txt")),
            source: QuerySourceBody(format!("payload-{rule_prefix}-{file_idx:03}-content")),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect();
    Ok(BatchQueryRequest {
        root: PathBuf::from("/repo"),
        corpus: QueryCorpus::Given(sources),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    })
}
