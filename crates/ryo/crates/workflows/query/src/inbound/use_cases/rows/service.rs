//! Private helpers for [`super::use_case::RowsUseCaseImpl`].

use super::errors::RunError;
use super::types::{RunReport, RunRequest};
use crate::application::pipeline::types::{Corpus, NamedQuery, QueryReport, QueryRequest};
use crate::domain::admit::types::{QueryApplicability, SourceLanguage};
use crate::domain::decode::service::project_rows;
use crate::domain::decode::types::{QueryPlurality, RowLimit};
use crate::outbound::corpus::types::{
    ClosedInventory, CorpusListing, ProjectAuthorityInputs, RepositorySource,
};
use crate::outbound::query_headings::interface::QueryHeadingsPort;
use crate::outbound::query_headings::types::{Heading, Message};
use ryo_language::{GivenProjectInventory, ProjectSearchScope};
use ryo_plan::{RuleId, WrittenText};
use ryo_ryoql::RyoQlQuery;
use std::collections::BTreeMap;

/// Determines [`QueryPlurality`] from the number of queries supplied in a [`RunRequest`].
pub(super) const fn plurality_of(query_count: usize) -> QueryPlurality {
    if query_count > 1_usize {
        QueryPlurality::Several
    } else {
        QueryPlurality::One
    }
}

/// Resolves ordered projection headings for every query in ordinal order before any corpus walk
/// or memory probe.
///
/// # Errors
///
/// Returns [`RunError::Query`] for the first refused query, prefixed with the rule ordinal
/// when `plurality` is [`QueryPlurality::Several`].
pub(super) fn resolve_all_headings<H>(
    headings_port: &H,
    queries: &[RyoQlQuery],
    plurality: QueryPlurality,
) -> Result<Vec<Vec<String>>, RunError>
where
    H: QueryHeadingsPort,
{
    let mut collected = Vec::with_capacity(queries.len());
    for (idx, query) in queries.iter().enumerate() {
        let ordinal = idx.saturating_add(1_usize);
        match headings_port.headings(query) {
            Ok(headings) => {
                collected.push(
                    headings
                        .into_iter()
                        .map(|heading| heading.as_ref().to_owned())
                        .collect(),
                );
            }
            Err(err) => {
                let reason = match plurality {
                    QueryPlurality::One => Message::from(err.to_string()),
                    QueryPlurality::Several => Message::from(format!("rule `{ordinal}`: {err}")),
                };
                return Err(RunError::Query { reason });
            }
        }
    }
    Ok(collected)
}

/// Numbers queries from 1 as [`RuleId`]s and constructs the single [`QueryRequest`] executed by the
/// pipeline.
pub(super) fn build_query_request(request: &RunRequest) -> (Vec<RuleId>, QueryRequest) {
    let mut rule_ids = Vec::with_capacity(request.queries.len());
    let mut rules = BTreeMap::new();

    for (idx, query) in request.queries.iter().enumerate() {
        let label = WrittenText::from(idx.saturating_add(1_usize).to_string());
        if let Ok(id) = RuleId::try_from(label) {
            rule_ids.push(id.clone());
            let _prev = rules.insert(
                id,
                NamedQuery {
                    observations: Vec::new(),
                    query: query.clone(),
                    applicability: QueryApplicability::Always,
                    parameters: BTreeMap::new(),
                    include: Vec::new(),
                    exclude: Vec::new(),
                },
            );
        }
    }

    let query_request = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: request.root.clone(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    };

    (rule_ids, query_request)
}

/// Converts a completed [`QueryReport`] and checked headings into a finished [`RunReport`].
pub(super) fn build_run_report(
    heading_names: &[Vec<String>],
    report: QueryReport,
    limit: RowLimit,
    plurality: QueryPlurality,
) -> RunReport {
    let projected = project_rows(heading_names, &report.rows, limit, plurality);
    RunReport {
        columns: projected.columns.into_iter().map(Heading::from).collect(),
        rows: projected.rows,
        unread: report.unread,
        total: projected.total,
        shown: projected.shown,
    }
}
