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
            SelectedHeadings::Port(port) => port
                .headings(query)
                .map(|items| {
                    items
                        .into_iter()
                        .map(|heading| ColumnName::from(heading.as_ref().to_owned()))
                        .collect()
                })
                .map_err(|err| QueryDiagnostic::from(err.to_string())),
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
                    let id = RuleId::try_from(label).map_err(|err| QueryError::Query {
                        reason: format!("invalid rule identifier for query `{ordinal}`: {err}"),
                    })?;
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
        self.instruments
            .measure(QueryUseCasePoint::RowsReport.into(), || {
                let projected = self.decode.project_rows(
                    heading_names,
                    &report.decoded.rows,
                    RowLimit::from(limit),
                    plurality,
                );
                RunReport {
                    columns: projected.columns,
                    rows: projected
                        .rows
                        .into_iter()
                        .map(QueryTableRow::from)
                        .collect(),
                    unread: report.unread.into_iter().map(UnreadFile::from).collect(),
                    total: projected.total,
                    shown: projected.shown,
                }
            })
    }

    /// Reads the configured memory budget ceiling through the unified budget service.
    fn read_memory_budget(&self) -> Result<MemoryBytes, QueryError> {
        let mem_point = PointName::from(QueryUseCasePoint::RowsMemory);
        let mem_start = self.instruments.enter(mem_point);
        let reading = self.budget.read_limit();
        self.instruments.leave(mem_start, &[]);
        reading.map_err(|err| QueryError::Io {
            what: FailedPort::Memory,
            reason: err.to_string(),
        })
    }

    /// Probes resident memory against `budget`, returning [`QueryError::MemoryBudgetExceeded`] if
    /// over budget or [`QueryError::Io`] on a memory probe failure.
    fn check_memory_within(&self, budget: MemoryBytes, plans: &[RuleId]) -> Result<(), QueryError> {
        let mem_point = PointName::from(QueryUseCasePoint::RowsMemory);
        let mem_start = self.instruments.enter(mem_point);
        let probe = self.budget.check_within(budget);
        self.instruments.leave(mem_start, &[]);
        let reading = probe.map_err(|err| QueryError::Io {
            what: FailedPort::Memory,
            reason: err.to_string(),
        })?;
        if reading.check == BudgetCheck::Exceeds {
            return Err(QueryError::MemoryBudgetExceeded {
                used: u64::from(reading.used),
                budget: u64::from(reading.limit),
                plans: plans.to_vec(),
            });
        }
        Ok(())
    }

    /// Checks resident memory against the unified budget service for `query` / `query_batch`.
    fn check_batch_budget(&self, plans: &[RuleId]) -> Result<(), QueryError> {
        let reading = self.budget.measure().map_err(|err| QueryError::Io {
            what: FailedPort::Memory,
            reason: err.to_string(),
        })?;
        if reading.check == BudgetCheck::Exceeds {
            return Err(QueryError::MemoryBudgetExceeded {
                used: u64::from(reading.used),
                budget: u64::from(reading.limit),
                plans: plans.to_vec(),
            });
        }
        Ok(())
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

        self.check_memory_within(budget, &planned.rule_ids)?;

        let checked = <E::Pipeline as PipelineServicePort>::Checked::from((&self.pipeline, || {
            self.check_memory_within(budget, &planned.rule_ids)
        }))
        .execute_checked(vec![planned.query_request]);
        let mut answers = checked.results;
        let Some(first) = answers.pop() else {
            return Err(QueryError::Execution {
                reason: EMPTY_PIPELINE_RESULT_MESSAGE.to_owned(),
            });
        };
        let report = first.map_err(|err| QueryError::from_rows_pipeline(err, plurality))?;
        checked.publish_gate?;

        Ok(self.finish_report(&planned.heading_names, report, request.limit, plurality))
    }
}

impl<E: QueryEnv> QueryUseCase for QueryUseCaseImpl<E> {
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        self.query_batch(vec![request])
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                Err(QueryError::Execution {
                    reason: EMPTY_PIPELINE_RESULT_MESSAGE.to_owned(),
                })
            })
    }

    fn query_batch(
        &self,
        requests: Vec<BatchQueryRequest>,
    ) -> Vec<Result<QueryReport, QueryError>> {
        let point = PointName::from(QueryUseCasePoint::Call);
        let start = self.instruments.enter(point);
        let batch_len = requests.len();
        let plans: Vec<RuleId> = requests
            .iter()
            .flat_map(|req| req.rules.keys().cloned())
            .collect();
        let answers = if let Err(budget_err) = self.check_batch_budget(&plans) {
            vec![Err(budget_err); batch_len]
        } else {
            let internal_requests = requests.into_iter().map(CorpusQueryRequest::from).collect();
            let checked =
                <E::Pipeline as PipelineServicePort>::Checked::from((&self.pipeline, || {
                    self.check_batch_budget(&plans)
                }))
                .execute_checked(internal_requests);
            let gate_err = checked.publish_gate.err();
            checked
                .results
                .into_iter()
                .map(|result| match result {
                    Ok(report) => match &gate_err {
                        Some(err) => Err(err.clone()),
                        None => Ok(QueryReport::from(report)),
                    },
                    Err(err) => Err(QueryError::from(err)),
                })
                .collect()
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
