//! Private helpers for [`super::use_case::RowsUseCaseImpl`].

use super::types::{PlannedRowsRequest, RunReport, RunRequest};
use crate::application::pipeline::types::{Corpus, CorpusQueryRequest, NamedQuery, QueryReport};
use crate::domain::admit::types::{QueryApplicability, SourceLanguage};
use crate::domain::decode::service::project_rows;
use crate::domain::decode::types::{QueryPlurality, RowLimit};
use crate::outbound::corpus::types::{
    ClosedInventory, CorpusListing, ProjectAuthorityInputs, RepositorySource,
};
use crate::outbound::query_headings::types::Heading;
use ryo_language::{GivenProjectInventory, ProjectSearchScope};
use ryo_plan::{RuleId, WrittenText};
use ryo_ryoql::RyoQlQuery;
use ryo_table::ColumnName;
use std::collections::BTreeMap;

/// Determines [`QueryPlurality`] from the queries supplied in a [`RunRequest`].
pub(super) const fn plurality_of(queries: &[RyoQlQuery]) -> QueryPlurality {
    if queries.len() > 1_usize {
        QueryPlurality::Several
    } else {
        QueryPlurality::One
    }
}

/// Numbers queries from 1 as zero-padded [`RuleId`]s so lexicographic `BTreeMap` order matches
/// exact input order even for 10 or more queries, and constructs the single [`CorpusQueryRequest`]
/// executed by the pipeline.
pub(super) fn build_query_request(request: &RunRequest) -> PlannedRowsRequest {
    let mut rule_ids = Vec::with_capacity(request.queries.len());
    let mut rules = BTreeMap::new();
    let width = request.queries.len().max(1_usize).to_string().len();

    for (idx, query) in request.queries.iter().enumerate() {
        let ordinal = idx.saturating_add(1_usize);
        let label = WrittenText::from(format!("{ordinal:0>width$}"));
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

    let query_request = CorpusQueryRequest {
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

    PlannedRowsRequest {
        rule_ids,
        query_request,
    }
}

/// Converts a completed [`QueryReport`] and checked headings into a finished [`RunReport`].
pub(super) fn build_run_report(
    heading_names: &[Vec<ColumnName>],
    report: QueryReport,
    limit: RowLimit,
    plurality: QueryPlurality,
) -> RunReport {
    let projected = project_rows(heading_names, &report.rows, limit, plurality);
    RunReport {
        columns: projected
            .columns
            .into_iter()
            .map(|col| Heading::from(col.as_ref()))
            .collect(),
        rows: projected.rows,
        unread: report.unread,
        total: projected.total,
        shown: projected.shown,
    }
}
