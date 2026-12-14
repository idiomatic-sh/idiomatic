//! Plain data types and closed instrumentation vocabulary for the `rows` use case.

use super::constants::{
    COUNT_QUERIES_IN, COUNT_ROWS_OUT, OUTCOME_OK, OUTCOME_REFUSED, POINT_ROWS, POINT_ROWS_MEMORY,
    POINT_ROWS_REPORT, POINT_ROWS_REQUEST, RULE_ID_SEPARATOR,
};
use crate::application::pipeline::types::{CorpusQueryRequest, Unread};
use crate::domain::decode::service::RowProjector;
use crate::domain::decode::types::{RowLimit, TabularRow};
use crate::outbound::query_headings::types::Heading;
use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};
use ryo_plan::lower::types::RuleId;
use ryo_ryoql::RyoQlQuery;
use ryo_table::{ColumnName, RowCount};
use std::path::PathBuf;

/// Input request for one tabular `query run` execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    /// Repository root directory to walk.
    pub root: PathBuf,
    /// Queries executed together, numbered from 1 in input order.
    pub queries: Vec<RyoQlQuery>,
    /// Maximum number of rows retained in the returned table (`RowLimit::default()` is 20).
    pub limit: RowLimit,
}

/// Finished tabular output produced by [`super::interface::RowsUseCase::rows`].
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunReport {
    /// Ordered column headings (`[rule,] <unioned headings...>, line, column`).
    pub columns: Vec<Heading>,
    /// Retained rows capped at `limit`.
    pub rows: Vec<TabularRow>,
    /// Files that could not be read.
    pub unread: Vec<Unread>,
    /// Total rows emitted across all queries before truncation.
    pub total: RowCount,
    /// Rows retained in `rows`, at most `limit`.
    pub shown: RowCount,
}

/// Dependencies shared by the two ends of a tabular query.
pub(super) struct RowsProjection<H, I> {
    /// Resolves each query's headings before execution.
    pub(super) headings: H,
    /// Union-heading projection for the completed report.
    pub(super) projector: RowProjector<I>,
    /// Recorder chosen when constructing the use case.
    pub(super) instruments: I,
}

/// Planned single-batch [`CorpusQueryRequest`] and assigned 1-based [`RuleId`]s for `rows`.
pub(super) struct PlannedRowsRequest {
    /// Projection headings in the same request order as the rule identifiers.
    pub(super) heading_names: Vec<Vec<ColumnName>>,
    /// Ordered rule identifiers matching the supplied queries.
    pub(super) rule_ids: Vec<RuleId>,
    /// Pipeline query request constructed for the batch.
    pub(super) query_request: CorpusQueryRequest,
}

/// Formats rule identifiers separated by [`RULE_ID_SEPARATOR`] directly into a formatter.
pub(super) struct RuleIdList<'a>(pub(super) &'a [RuleId]);

impl core::fmt::Display for RuleIdList<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for (index, id) in self.0.iter().enumerate() {
            if index > 0_usize {
                f.write_str(RULE_ID_SEPARATOR)?;
            }
            write!(f, "{id}")?;
        }
        Ok(())
    }
}

/// Closed vocabulary of `rows` measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RowsPoint {
    /// `query.rows`: whole `rows` call.
    Rows,
    /// Validate headings and number queries before executing the batch.
    Request,
    /// Assemble the projected table after successful execution.
    Report,
    /// `query.rows.memory`: resident-memory budget checks before and after execution.
    Memory,
}

impl From<RowsPoint> for PointName {
    fn from(value: RowsPoint) -> Self {
        match value {
            RowsPoint::Rows => const { point_literal(POINT_ROWS) },
            RowsPoint::Request => const { point_literal(POINT_ROWS_REQUEST) },
            RowsPoint::Report => const { point_literal(POINT_ROWS_REPORT) },
            RowsPoint::Memory => const { point_literal(POINT_ROWS_MEMORY) },
        }
    }
}

/// Closed vocabulary of `rows` count names mapped to `instrumentation::CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RowsCount {
    /// Number of queries supplied in `RunRequest`.
    QueriesIn,
    /// Total rows counted before truncation.
    RowsOut,
}

impl From<RowsCount> for CountName {
    fn from(value: RowsCount) -> Self {
        match value {
            RowsCount::QueriesIn => const { count_literal(COUNT_QUERIES_IN) },
            RowsCount::RowsOut => const { count_literal(COUNT_ROWS_OUT) },
        }
    }
}

/// Closed vocabulary of `rows` outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RowsOutcome {
    /// Table built cleanly within budget.
    Ok,
    /// Request refused or failed.
    Refused,
}

impl From<RowsOutcome> for OutcomeName {
    fn from(value: RowsOutcome) -> Self {
        match value {
            RowsOutcome::Ok => const { outcome_literal(OUTCOME_OK) },
            RowsOutcome::Refused => const { outcome_literal(OUTCOME_REFUSED) },
        }
    }
}
