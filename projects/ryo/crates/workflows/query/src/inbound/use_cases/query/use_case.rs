//! Unified `query` use-case implementation handling single and batched findings, tabular row
//! projection, memory-budget checks, and cumulative session reporting.

use super::constants::EMPTY_PIPELINE_RESULT_MESSAGE;
use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::types::{
    BatchQueryRequest, FailedPort, MaxRows, PlannedRowsRequest, QueryDiagnostic, QueryReport,
    QuerySessionLine, QueryTableRow, QueryUseCaseOutcome, QueryUseCasePoint, RowsCount, RunReport,
    RunRequest, SelectedHeadings, SessionReportOutput, UnreadFile,
};
use crate::application::budget::interface::BudgetServicePort;
use crate::application::budget::types::{BudgetGateFailure, BudgetGateMode};
use crate::application::pipeline::interface::{
    CheckedPipelineServicePort as _, PipelineServicePort,
};
use crate::application::pipeline::types::{
    Corpus, CorpusQueryRequest, NamedQuery, PipelineReport, UnclaimedPolicy,
};
use crate::domain::admit::types::{QueryApplicability, SourceLanguage};
use crate::domain::decode::interface::DecodeServicePort;
use crate::domain::decode::types::{QueryPlurality, RowLimit};
use crate::outbound::corpus::types::{
    ClosedInventory, CorpusListing, ProjectAuthorityInputs, RepositorySource,
};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::{GivenProjectInventory, ProjectSearchScope};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::ColumnName;
use std::collections::BTreeMap;

/// Static collaborator environment bound to [`QueryUseCaseImpl`].
pub(super) trait QueryEnv: Send + Sync {
    /// Query execution pipeline shared across batches and rows projections.
    type Pipeline: PipelineServicePort;
    /// Default query headings port.
    type Headings: QueryHeadingsOutboundPort;
    /// Caller-supplied heading resolution hook.
    type CustomHeadings: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync;
    /// Union-heading tabular row decoder.
    type Decode: DecodeServicePort;
    /// Unified resident-memory budget guard shared across `query`, `rows`, `check_budget`, and
    /// cross-file evaluation.
    type Budget: BudgetServicePort;
    /// Caller-selected measurement recorder.
    type Instruments: Instruments;
}

/// Unified query execution, tabular projection, budget check, and session reporting use case.
pub(super) struct QueryUseCaseImpl<E: QueryEnv> {
    /// Pipeline shared across batches and rows projections.
    pipeline: E::Pipeline,
    /// Query headings resolver (empty adapter or caller-supplied hook).
    headings: SelectedHeadings<E::Headings, E::CustomHeadings>,
    /// Union-heading row projection domain service.
    decode: E::Decode,
    /// Unified resident-memory budget guard.
    budget: E::Budget,
    /// Caller-selected measurement recorder.
    instruments: E::Instruments,
}

impl<E: QueryEnv> QueryUseCaseImpl<E> {
    /// Constructs the unified `query` use-case implementation with its bound collaborators.
    #[must_use = "invoke the constructed query use case"]
    pub(super) const fn new(
        pipeline: E::Pipeline,
        headings: SelectedHeadings<E::Headings, E::CustomHeadings>,
        decode: E::Decode,
        budget: E::Budget,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            pipeline,
            headings,
            decode,
            budget,
            instruments,
        }
    }

    /// Resolves headings for one query via the configured adapter or custom hook.
    fn resolve_query_headings(
        &self,
        query: &RyoQlQuery,
    ) -> Result<Vec<ColumnName>, QueryDiagnostic> {
        match &self.headings {
            SelectedHeadings::Port(port) => match port.headings(query) {
                Ok(items) => {
                    let mut columns = Vec::with_capacity(items.len());
                    for heading in items {
                        columns.push(ColumnName::from(heading.as_ref().to_owned()));
                    }
                    Ok(columns)
                }
                Err(err) => Err(QueryDiagnostic::from(err.to_string())),
            },
            SelectedHeadings::Custom(callback) => callback(query),
        }
    }

    /// Resolves headings before planning so a refused query never reaches the pipeline.
    fn prepare_request(
        &self,
        request: &RunRequest,
        plurality: QueryPlurality,
    ) -> Result<PlannedRowsRequest, QueryError> {
        self.instruments
            .measure_result(QueryUseCasePoint::RowsRequest.into(), || {
                let mut heading_names = Vec::with_capacity(request.queries.len());
                for (idx, query) in request.queries.iter().enumerate() {
                    let ordinal = idx.saturating_add(1_usize);
                    match self.resolve_query_headings(query) {
                        Ok(headings) => heading_names.push(headings),
                        Err(err) => {
                            let reason = match plurality {
                                QueryPlurality::One => err.0,
                                QueryPlurality::Several => format!("rule `{ordinal}`: {err}"),
                            };
                            return Err(QueryError::Query { reason });
                        }
                    }
                }
                let mut rule_ids = Vec::with_capacity(request.queries.len());
                let mut rules = BTreeMap::new();
                let width = request.queries.len().max(1_usize).to_string().len();

                for (idx, query) in request.queries.iter().enumerate() {
                    let ordinal = idx.saturating_add(1_usize);
                    let label = WrittenText::from(format!("{ordinal:0>width$}"));
                    let id = match RuleId::try_from(label) {
                        Ok(id) => id,
                        Err(err) => {
                            return Err(QueryError::Query {
                                reason: format!(
                                    "invalid rule identifier for query `{ordinal}`: {err}"
                                ),
                            });
                        }
                    };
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
                    row_keeping: Some(RowKeeping::EveryRow),
                    unclaimed: Some(UnclaimedPolicy::Report),
                };

                Ok(PlannedRowsRequest {
                    heading_names,
                    rule_ids,
                    query_request,
                })
            })
    }

    /// Converts a completed pipeline report and checked headings into a finished [`RunReport`].
    fn finish_report(
        &self,
        heading_names: &[Vec<ColumnName>],
        report: PipelineReport,
        limit: MaxRows,
        plurality: QueryPlurality,
    ) -> RunReport {
        let point = PointName::from(QueryUseCasePoint::RowsReport);
        let start = self.instruments.enter(point);
        let projected = self.decode.project_rows(
            heading_names,
            &report.decoded.rows,
            RowLimit::from(limit),
            plurality,
        );
        let mut rows = Vec::with_capacity(projected.rows.len());
        for row in projected.rows {
            rows.push(QueryTableRow::from(row));
        }
        let mut unread = Vec::with_capacity(report.unread.len());
        for item in report.unread {
            unread.push(UnreadFile::from(item));
        }
        let finished = RunReport {
            columns: projected.columns,
            rows,
            unread,
            total: projected.total,
            shown: projected.shown,
        };
        self.instruments.leave(start, &[]);
        finished
    }

    /// Reads the configured memory budget ceiling through the unified budget service.
    fn read_memory_budget(&self) -> Result<MemoryBytes, QueryError> {
        let mem_point = PointName::from(QueryUseCasePoint::RowsMemory);
        let mem_start = self.instruments.enter(mem_point);
        let reading = self.budget.read_limit();
        self.instruments.leave(mem_start, &[]);
        match reading {
            Ok(bytes) => Ok(bytes),
            Err(err) => Err(QueryError::Io {
                what: FailedPort::Memory,
                reason: err.to_string(),
            }),
        }
    }

    /// Executes the full validated `rows` flow and returns the finished table or refusal.
    fn run_rows(&self, request: RunRequest) -> Result<RunReport, QueryError> {
        if request.root.to_str().is_none() {
            return Err(QueryError::PathNotText { path: request.root });
        }

        let plurality = if request.queries.len() > 1_usize {
            QueryPlurality::Several
        } else {
            QueryPlurality::One
        };
        let planned = self.prepare_request(&request, plurality)?;
        let budget = self.read_memory_budget()?;
        let gate_mode = BudgetGateMode::Within {
            limit: budget,
            point: PointName::from(QueryUseCasePoint::RowsMemory),
        };
        if let Err(failure) = self.budget.publish_gate(gate_mode)() {
            return Err(match failure {
                BudgetGateFailure::Unreadable(err) => QueryError::Io {
                    what: FailedPort::Memory,
                    reason: err.to_string(),
                },
                BudgetGateFailure::Exceeded { used, limit } => QueryError::MemoryBudgetExceeded {
                    used: u64::from(used),
                    budget: u64::from(limit),
                    plans: planned.rule_ids,
                },
            });
        }

        let gate = self.budget.publish_gate(gate_mode);
        let checked = <E::Pipeline as PipelineServicePort>::Checked::from((&self.pipeline, gate))
            .execute_checked(vec![planned.query_request]);
        let mut answers = checked.results;
        let Some(first) = answers.pop() else {
            return Err(QueryError::Execution {
                reason: EMPTY_PIPELINE_RESULT_MESSAGE.to_owned(),
            });
        };
        let report = match first {
            Ok(report) => report,
            Err(err) => return Err(QueryError::from_rows_pipeline(err, plurality)),
        };
        if let Err(failure) = checked.publish_gate {
            return Err(match failure {
                BudgetGateFailure::Unreadable(err) => QueryError::Io {
                    what: FailedPort::Memory,
                    reason: err.to_string(),
                },
                BudgetGateFailure::Exceeded { used, limit } => QueryError::MemoryBudgetExceeded {
                    used: u64::from(used),
                    budget: u64::from(limit),
                    plans: planned.rule_ids,
                },
            });
        }

        Ok(self.finish_report(&planned.heading_names, report, request.limit, plurality))
    }
}

impl<E: QueryEnv> QueryUseCase for QueryUseCaseImpl<E> {
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        match self.query_batch(vec![request]).into_iter().next() {
            Some(result) => result,
            None => Err(QueryError::Execution {
                reason: EMPTY_PIPELINE_RESULT_MESSAGE.to_owned(),
            }),
        }
    }

    fn query_batch(
        &self,
        requests: Vec<BatchQueryRequest>,
    ) -> Vec<Result<QueryReport, QueryError>> {
        let point = PointName::from(QueryUseCasePoint::Call);
        let start = self.instruments.enter(point);
        let batch_len = requests.len();
        let mut plans = Vec::new();
        for req in &requests {
            for key in req.rules.keys() {
                plans.push(key.clone());
            }
        }
        let answers = if let Err(failure) = self.budget.publish_gate(BudgetGateMode::Effective)() {
            let budget_err = match failure {
                BudgetGateFailure::Unreadable(err) => QueryError::Io {
                    what: FailedPort::Memory,
                    reason: err.to_string(),
                },
                BudgetGateFailure::Exceeded { used, limit } => QueryError::MemoryBudgetExceeded {
                    used: u64::from(used),
                    budget: u64::from(limit),
                    plans,
                },
            };
            vec![Err(budget_err); batch_len]
        } else {
            let mut internal_requests = Vec::with_capacity(batch_len);
            for req in requests {
                internal_requests.push(CorpusQueryRequest::from(req));
            }
            let gate = self.budget.publish_gate(BudgetGateMode::Effective);
            let checked =
                <E::Pipeline as PipelineServicePort>::Checked::from((&self.pipeline, gate))
                    .execute_checked(internal_requests);
            let gate_err = match checked.publish_gate {
                Ok(()) => None,
                Err(BudgetGateFailure::Unreadable(err)) => Some(QueryError::Io {
                    what: FailedPort::Memory,
                    reason: err.to_string(),
                }),
                Err(BudgetGateFailure::Exceeded { used, limit }) => {
                    Some(QueryError::MemoryBudgetExceeded {
                        used: u64::from(used),
                        budget: u64::from(limit),
                        plans,
                    })
                }
            };
            let mut mapped = Vec::with_capacity(checked.results.len());
            for result in checked.results {
                let entry = match result {
                    Ok(report) => match &gate_err {
                        Some(err) => Err(err.clone()),
                        None => Ok(QueryReport::from(report)),
                    },
                    Err(err) => Err(QueryError::from(err)),
                };
                mapped.push(entry);
            }
            mapped
        };
        self.instruments
            .outcome(point, OutcomeName::from(QueryUseCaseOutcome::Completed));
        self.instruments.leave(start, &[]);
        answers
    }

    fn rows(&self, request: RunRequest) -> Result<RunReport, QueryError> {
        let point = PointName::from(QueryUseCasePoint::Rows);
        let start = self.instruments.enter(point);
        let queries_in = u64::try_from(request.queries.len()).unwrap_or(u64::MAX);
        let result = self.run_rows(request);
        let (outcome, rows_out) = match &result {
            Ok(report) => (
                QueryUseCaseOutcome::Ok,
                u64::try_from(usize::from(report.total)).unwrap_or(u64::MAX),
            ),
            Err(_) => (QueryUseCaseOutcome::Refused, 0_u64),
        };
        self.instruments.outcome(point, OutcomeName::from(outcome));
        let counts = [
            MeasurementCount {
                name: CountName::from(RowsCount::QueriesIn),
                value: CountAmount::from(queries_in),
            },
            MeasurementCount {
                name: CountName::from(RowsCount::RowsOut),
                value: CountAmount::from(rows_out),
            },
        ];
        self.instruments.leave(start, &counts);
        result
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        self.budget.budget().map_err(QueryError::from)
    }

    fn session_report(&self) -> SessionReportOutput {
        match self.pipeline.session_report() {
            Some(line) => SessionReportOutput::Line(QuerySessionLine(line.as_ref().to_owned())),
            None => SessionReportOutput::Absent,
        }
    }
}
