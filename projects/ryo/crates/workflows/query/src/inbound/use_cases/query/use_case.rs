//! Unified `query` use-case implementation handling single and batched findings, tabular row
//! projection, memory-budget checks, and cumulative session reporting.

use super::constants::EMPTY_PIPELINE_RESULT_MESSAGE;
use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::types::{
    BatchQueryRequest, Boundary, FailedPort, MaxRows, PlannedRowsRequest, QueryBatchReport,
    QueryBuildIdentity, QueryBuildTag, QueryCacheKeepOutcome, QueryCacheSnapshot, QueryDiagnostic,
    QueryNumber, QueryReport, QueryRoundTally, QuerySessionLine, QueryUseCaseOutcome,
    QueryUseCasePoint, RowsCount, RunReport, RunRequest, SelectedHeadings, SessionReportOutput,
};
use crate::application::budget::interface::{BudgetScopeServicePort as _, BudgetServicePort};
use crate::application::budget::types::{BudgetCapturePolicy, BudgetGateFailure, BudgetGateMode};
use crate::application::pipeline::interface::{
    CheckedPipelineServicePort as _, PipelineServicePort,
};
use crate::application::pipeline::types::{
    Corpus, CorpusQueryRequest, NamedQuery, PipelineReport, UnclaimedPolicy,
};
use crate::domain::admit::types::{QueryApplicability, SourceLanguage};
use crate::domain::decode::interface::DecodeServicePort;
use crate::domain::decode::types::{QueryPlurality, RowLimit};
use crate::outbound::cache::types::{CachePersistence, Kept};
use crate::outbound::corpus::types::{
    ClosedInventory, CorpusListing, ProjectAuthorityInputs, RepositorySource,
};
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
                        Ok(headings) => heading_names
                            .push(crate::domain::decode::types::QueryColumnHeadings(headings)),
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
        heading_names: &[crate::domain::decode::types::QueryColumnHeadings],
        report: PipelineReport,
        limit: MaxRows,
        plurality: QueryPlurality,
        round_tally: QueryRoundTally,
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
            rows.push(Boundary::from(row).0);
        }
        let mut unread = Vec::with_capacity(report.unread.len());
        for item in report.unread {
            unread.push(Boundary::from(item).0);
        }
        let finished = RunReport {
            columns: projected.columns,
            rows,
            unread,
            total: projected.total,
            shown: projected.shown,
            round_tally,
        };
        self.instruments.leave(start, &[]);
        finished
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
        let mem_point = PointName::from(QueryUseCasePoint::RowsMemory);
        let mem_start = self.instruments.enter(mem_point);
        let mut budget_scope = <E::Budget as BudgetServicePort>::Scope::from((
            &self.budget,
            BudgetCapturePolicy::ReadLimit,
        ));
        let limit_reading = budget_scope.capture();
        self.instruments.leave(mem_start, &[]);
        let captured_limit = match limit_reading {
            Ok(limit) => limit,
            Err(err) => {
                return Err(QueryError::Io {
                    what: FailedPort::Memory,
                    reason: err.to_string(),
                });
            }
        };
        let gate_mode = BudgetGateMode::Within {
            limit: captured_limit,
            point: mem_point,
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
            .execute_checked(crate::application::pipeline::types::CorpusQueryRequests(
                vec![planned.query_request],
            ));
        let round_tally = Boundary::from(checked.round_tally).0;
        let mut answers = checked.results;
        let Some(first) = answers.pop() else {
            return Err(QueryError::Execution {
                reason: EMPTY_PIPELINE_RESULT_MESSAGE.to_owned(),
            });
        };
        let report = match first {
            Ok(report) => report,
            Err(err) => return Err(Boundary::from((err, plurality)).0),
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

        Ok(self.finish_report(
            &planned.heading_names,
            report,
            request.limit,
            plurality,
            round_tally,
        ))
    }

    /// Executes an admitted batch against the pipeline under `gate_mode` and attaches the typed
    /// per-round tally to both the batch and every successful slot report.
    fn run_checked_query_batch(
        &self,
        requests: Vec<BatchQueryRequest>,
        plans: Vec<RuleId>,
        gate_mode: BudgetGateMode,
    ) -> QueryBatchReport<QueryError> {
        let mut internal_requests = Vec::with_capacity(requests.len());
        for req in requests {
            internal_requests.push(CorpusQueryRequest::from(req));
        }
        let gate = self.budget.publish_gate(gate_mode);
        let checked = <E::Pipeline as PipelineServicePort>::Checked::from((&self.pipeline, gate))
            .execute_checked(crate::application::pipeline::types::CorpusQueryRequests(
                internal_requests,
            ));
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
        let mut round_tally = Boundary::from(checked.round_tally).0;
        let mut mapped = Vec::with_capacity(checked.results.len());
        let mut gate_rejected = 0_usize;
        for result in checked.results {
            let entry = match result {
                Ok(report) => {
                    if let Some(err) = &gate_err {
                        gate_rejected = gate_rejected.saturating_add(1_usize);
                        Err(err.clone())
                    } else {
                        let mut public_report = Boundary::from(report).0;
                        public_report.round_tally = round_tally.clone();
                        Ok(public_report)
                    }
                }
                Err(err) => Err(Boundary::from(err).0),
            };
            mapped.push(entry);
        }
        if let Some(err) = gate_err
            && gate_rejected > 0_usize
        {
            let added = i64::try_from(gate_rejected).unwrap_or(i64::MAX);
            let next_failed = QueryNumber(round_tally.failed_calls.0.saturating_add(added));
            round_tally.failed_calls = next_failed;
            round_tally.refused = next_failed;
            let key = QueryDiagnostic::from(err.to_string());
            let prev = round_tally.reasons.get(&key).copied().unwrap_or_default();
            let _old = round_tally
                .reasons
                .insert(key, QueryNumber(prev.0.saturating_add(added)));
        }
        QueryBatchReport {
            results: mapped,
            round_tally,
        }
    }
}

impl<E: QueryEnv> QueryUseCase for QueryUseCaseImpl<E> {
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        match self
            .query_batch_with_tally(super::types::BatchQueryRequests(vec![request]))
            .results
            .into_iter()
            .next()
        {
            Some(result) => result,
            None => Err(QueryError::Execution {
                reason: EMPTY_PIPELINE_RESULT_MESSAGE.to_owned(),
            }),
        }
    }

    fn query_batch(
        &self,
        requests: super::types::BatchQueryRequests,
    ) -> super::types::BatchQueryOutcomes {
        super::types::BatchQueryOutcomes(self.query_batch_with_tally(requests).results)
    }

    fn query_batch_with_tally(
        &self,
        requests: super::types::BatchQueryRequests,
    ) -> QueryBatchReport<QueryError> {
        let requests = requests.0;
        let point = PointName::from(QueryUseCasePoint::Call);
        let start = self.instruments.enter(point);
        let batch_len = requests.len();
        let mut plans = Vec::new();
        for req in &requests {
            for key in req.rules.keys() {
                plans.push(key.clone());
            }
        }
        let mut budget_scope = <E::Budget as BudgetServicePort>::Scope::from((
            &self.budget,
            BudgetCapturePolicy::Effective,
        ));
        let gate_mode = match budget_scope.capture() {
            Ok(captured_limit) => {
                let mode = BudgetGateMode::WithinUnmeasured {
                    limit: captured_limit,
                };
                match self.budget.publish_gate(mode)() {
                    Ok(()) => Ok(mode),
                    Err(BudgetGateFailure::Unreadable(err)) => Err(QueryError::Io {
                        what: FailedPort::Memory,
                        reason: err.to_string(),
                    }),
                    Err(BudgetGateFailure::Exceeded { used, limit }) => {
                        Err(QueryError::MemoryBudgetExceeded {
                            used: u64::from(used),
                            budget: u64::from(limit),
                            plans: plans.clone(),
                        })
                    }
                }
            }
            Err(err) => Err(QueryError::Io {
                what: FailedPort::Memory,
                reason: err.to_string(),
            }),
        };
        let batch_report = match gate_mode {
            Ok(mode) => self.run_checked_query_batch(requests, plans, mode),
            Err(err) => {
                let failed = QueryNumber(i64::try_from(batch_len).unwrap_or(i64::MAX));
                let mut reasons = BTreeMap::new();
                if batch_len > 0_usize {
                    let _prev = reasons.insert(QueryDiagnostic::from(err.to_string()), failed);
                }
                QueryBatchReport {
                    results: vec![Err(err); batch_len],
                    round_tally: QueryRoundTally {
                        calls: failed,
                        requests: QueryNumber(i64::try_from(plans.len()).unwrap_or(i64::MAX)),
                        failed_calls: failed,
                        refused: failed,
                        reasons,
                        ..QueryRoundTally::default()
                    },
                }
            }
        };
        self.instruments
            .outcome(point, OutcomeName::from(QueryUseCaseOutcome::Completed));
        self.instruments.leave(start, &[]);
        batch_report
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
        self.budget.budget().map_err(|err| Boundary::from(err).0)
    }

    fn session_report(&self) -> SessionReportOutput {
        match self.pipeline.session_report() {
            crate::outbound::session_report::types::FormattedSessionReport::Text(line) => {
                SessionReportOutput::Line(QuerySessionLine(line.as_ref().to_owned()))
            }
            crate::outbound::session_report::types::FormattedSessionReport::Silent => {
                SessionReportOutput::Absent
            }
        }
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError> {
        let persistence = Boundary::from(self.pipeline.cache_persistence()).0;
        match self.pipeline.cache_read() {
            Ok(kept) => {
                let mut scopes = Vec::with_capacity(kept.scopes.len());
                for entry in kept.scopes {
                    scopes.push(Boundary::from(entry).0);
                }
                Ok(QueryCacheSnapshot {
                    scopes,
                    persistence,
                })
            }
            Err(err) => Err(QueryError::Io {
                what: FailedPort::Cache,
                reason: err.to_string(),
            }),
        }
    }

    fn cache_keep(
        &self,
        scopes: super::types::QueryKeptScopes,
    ) -> Result<QueryCacheKeepOutcome, QueryError> {
        let persistence = self.pipeline.cache_persistence();
        let kept = Kept::from(scopes.0);
        match self.pipeline.cache_keep(&kept) {
            Ok(()) => Ok(match persistence {
                CachePersistence::Active => QueryCacheKeepOutcome::Kept,
                CachePersistence::Discard => QueryCacheKeepOutcome::Discarded,
            }),
            Err(err) => Err(QueryError::Io {
                what: FailedPort::Cache,
                reason: err.to_string(),
            }),
        }
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError> {
        match self.pipeline.cache_build_identity() {
            Ok(crate::outbound::cache::types::BuildIdentityLookup::Present(identity)) => Ok(
                QueryBuildIdentity::Tagged(QueryBuildTag(identity.as_ref().to_owned())),
            ),
            Ok(crate::outbound::cache::types::BuildIdentityLookup::Absent) => {
                Ok(QueryBuildIdentity::Unscoped)
            }
            Err(err) => Err(QueryError::Io {
                what: FailedPort::Cache,
                reason: err.to_string(),
            }),
        }
    }

    fn verify_scheduler(&self) -> Result<(), QueryError> {
        self.pipeline
            .verify_scheduler()
            .map_err(|err| Boundary::from(err).0)
    }
}
