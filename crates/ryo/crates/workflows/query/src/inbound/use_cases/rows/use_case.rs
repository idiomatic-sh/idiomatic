//! The `rows` use case implementation, static collaborator environment, and ports bundle.

use super::constants::EMPTY_PIPELINE_RESULT_MESSAGE;
use super::errors::RowsError;
use super::interface::RowsUseCase;
use super::service::{build_query_request, build_run_report, plurality_of};
use super::types::{RowsCount, RowsOutcome, RowsPoint, RunReport, RunRequest};
use crate::application::pipeline::service::{PipelineEnv, PipelineParts, PipelineService};
use crate::application::pipeline::types::{Port, UnclaimedPolicy};
use crate::domain::decode::types::QueryPlurality;
use crate::domain::route::types::RequestHosts;
use crate::outbound::cache::interface::CachePort;
use crate::outbound::corpus::interface::CorpusPort;
use crate::outbound::corpus::types::ReadFailure;
use crate::outbound::load::interface::LoadPort;
use crate::outbound::memory::interface::MemoryPort;
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::path_globs::interface::PathGlobsPort;
use crate::outbound::query_headings::interface::QueryHeadingsPort;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::interface::RefusalPort;
use crate::outbound::scheduler::interface::SchedulerPort;
use crate::outbound::session_report::interface::SessionReportPort;
use core::fmt;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::{CrossFile, ProjectPopulation, RowKeeping, Scan};
use ryo_language::LanguagePort;
use ryo_plan::RuleId;
use ryo_ryoql::RyoQlQuery;
use ryo_table::{ColumnName, PackTables};

/// Static collaborator environment binding every port, engine service, memory probe, headings
/// checker, and measurement kit for [`RowsUseCaseImpl`].
pub trait RowsEnv: Send + Sync {
    /// Cross-file execution engine.
    type CrossFile: CrossFile<Host = RequestHosts>;
    /// Per-file scan engine sharing store and project population types with `CrossFile`.
    type Scan: Scan<
            Store = <Self::CrossFile as CrossFile>::Store,
            Host = RequestHosts,
            Project = ProjectPopulation<
                <<Self::CrossFile as CrossFile>::Store as PackTables>::Packed,
                <Self::CrossFile as CrossFile>::Instruments,
                <Self::CrossFile as CrossFile>::Symbols,
            >,
        >;
    /// Linked languages port.
    type Language: LanguagePort;
    /// Rule-group loader port.
    type Load: LoadPort;
    /// Repository corpus port.
    type Corpus: CorpusPort;
    /// Path glob matcher port.
    type PathGlobs: PathGlobsPort;
    /// Cross-run findings cache port.
    type Cache: CachePort;
    /// Per-round session tally sink port.
    type SessionReport: SessionReportPort;
    /// Refused-query span attribution port.
    type Refusal: RefusalPort;
    /// Worker scheduler port.
    type Scheduler: SchedulerPort;
    /// Host memory budget and resident-bytes probe.
    type Memory: MemoryPort;
    /// Ordered query projection headings resolver.
    type Headings: QueryHeadingsPort;
    /// Measuring kit.
    type Instruments: Instruments + Clone;
}

/// Concrete collaborator ports supplied to [`RowsUseCaseImpl::new`].
pub struct RowsPorts<E: RowsEnv> {
    /// Per-file scan engine.
    pub scan: E::Scan,
    /// Cross-file evaluation engine.
    pub cross_file: E::CrossFile,
    /// Linked languages port.
    pub language: E::Language,
    /// Rule-group loader port.
    pub load: E::Load,
    /// Repository corpus port.
    pub corpus: E::Corpus,
    /// Path glob compiler and matcher port.
    pub path_globs: E::PathGlobs,
    /// Cross-run findings cache port.
    pub cache: E::Cache,
    /// Round measurement tally sink port.
    pub session_report: E::SessionReport,
    /// Refused-query attribution port.
    pub refusal: E::Refusal,
    /// Worker scheduler port.
    pub scheduler: E::Scheduler,
    /// Host memory probe.
    pub memory: E::Memory,
    /// Projection headings resolver.
    pub headings: E::Headings,
}

impl<E: RowsEnv> fmt::Debug for RowsPorts<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(RowsPorts))
            .finish_non_exhaustive()
    }
}

impl<E: RowsEnv> PipelineEnv for RowsPorts<E> {
    type CrossFile = E::CrossFile;
    type Scan = E::Scan;
    type Language = E::Language;
    type Load = E::Load;
    type Corpus = E::Corpus;
    type PathGlobs = E::PathGlobs;
    type Cache = E::Cache;
    type SessionReport = E::SessionReport;
    type Refusal = E::Refusal;
    type Scheduler = E::Scheduler;
    type Instruments = E::Instruments;
}

/// Implements [`RowsUseCase`] over [`PipelineService`], [`MemoryPort`], and [`QueryHeadingsPort`].
pub struct RowsUseCaseImpl<E: RowsEnv> {
    /// Underlying nine-step query execution pipeline.
    pipeline: PipelineService<RowsPorts<E>>,
    /// Memory budget and resident-bytes guard.
    memory: E::Memory,
    /// Pre-walk query headings validator.
    headings: E::Headings,
    /// Measuring kit.
    instruments: E::Instruments,
}

impl<E: RowsEnv> RowsUseCaseImpl<E> {
    /// Builds a [`RowsUseCaseImpl`] from its injected ports and measurement kit.
    #[must_use = "invoke rows() on the constructed RowsUseCaseImpl"]
    pub fn new(ports: RowsPorts<E>, instruments: E::Instruments) -> Self {
        let pipeline = PipelineService::new_with_policy(
            PipelineParts {
                scan: ports.scan,
                cross_file: ports.cross_file,
                language: ports.language,
                load: ports.load,
                corpus: ports.corpus,
                path_globs: ports.path_globs,
                cache: ports.cache,
                session_report: ports.session_report,
                refusal: ports.refusal,
                scheduler: ports.scheduler,
                instruments: instruments.clone(),
            },
            RowKeeping::EveryRow,
            UnclaimedPolicy::Report,
        );
        Self {
            pipeline,
            memory: ports.memory,
            headings: ports.headings,
            instruments,
        }
    }

    /// Resolves ordered projection headings for every query before any corpus walk or memory probe.
    fn resolve_all_headings(
        &self,
        queries: &[RyoQlQuery],
        plurality: QueryPlurality,
    ) -> Result<Vec<Vec<ColumnName>>, RowsError> {
        let mut collected = Vec::with_capacity(queries.len());
        for (idx, query) in queries.iter().enumerate() {
            let ordinal = idx.saturating_add(1_usize);
            match self.headings.headings(query) {
                Ok(headings) => {
                    collected.push(
                        headings
                            .into_iter()
                            .map(|heading| ColumnName::from(heading.as_ref().to_owned()))
                            .collect(),
                    );
                }
                Err(err) => {
                    let reason = match plurality {
                        QueryPlurality::One => Message::from(err.to_string()),
                        QueryPlurality::Several => {
                            Message::from(format!("rule `{ordinal}`: {err}"))
                        }
                    };
                    return Err(RowsError::Query { reason });
                }
            }
        }
        Ok(collected)
    }

    /// Probes resident memory against `budget`, returning [`RowsError::MemoryBudgetExceeded`] if
    /// over budget or [`RowsError::Io`] on a memory probe failure.
    fn check_memory_within(&self, budget: MemoryBytes, plans: &[RuleId]) -> Result<(), RowsError> {
        let mem_point = PointName::from(RowsPoint::Memory);
        let mem_start = self.instruments.enter(mem_point);
        let probe = self.memory.resident_bytes();
        self.instruments.leave(mem_start, &[]);
        let used = probe.map_err(|err| RowsError::Io {
            what: Port::Memory,
            reason: ReadFailure::from(err.to_string()),
        })?;
        if used > budget {
            return Err(RowsError::MemoryBudgetExceeded {
                used,
                budget,
                plans: plans.to_vec(),
            });
        }
        Ok(())
    }

    /// Executes the full validated `rows` flow and returns the finished table or refusal.
    fn run_rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        if request.root.to_str().is_none() {
            return Err(RowsError::PathNotText { path: request.root });
        }

        let plurality = plurality_of(&request.queries);
        let heading_names = self.resolve_all_headings(&request.queries, plurality)?;
        let planned = build_query_request(&request);

        let mem_point = PointName::from(RowsPoint::Memory);
        let mem_start = self.instruments.enter(mem_point);
        let budget_res = self.memory.budget();
        self.instruments.leave(mem_start, &[]);
        let budget = budget_res.map_err(|err| RowsError::Io {
            what: Port::Memory,
            reason: ReadFailure::from(err.to_string()),
        })?;

        self.check_memory_within(budget, &planned.rule_ids)?;

        let checked = self
            .pipeline
            .execute_checked(vec![planned.query_request], || {
                self.check_memory_within(budget, &planned.rule_ids)
            });
        let mut answers = checked.results;
        let Some(first) = answers.pop() else {
            return Err(RowsError::Evaluate {
                reason: Message::from(EMPTY_PIPELINE_RESULT_MESSAGE),
            });
        };
        let report = first.map_err(|err| RowsError::from_pipeline(err, plurality))?;
        checked.publish_gate?;

        Ok(build_run_report(
            &heading_names,
            report,
            request.limit,
            plurality,
        ))
    }
}

impl<E: RowsEnv> fmt::Debug for RowsUseCaseImpl<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(RowsUseCaseImpl))
            .finish_non_exhaustive()
    }
}

impl<E: RowsEnv> RowsUseCase for RowsUseCaseImpl<E> {
    fn rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        let point = PointName::from(RowsPoint::Rows);
        let start = self.instruments.enter(point);
        let queries_in = u64::try_from(request.queries.len()).unwrap_or(u64::MAX);
        let result = self.run_rows(request);
        let (outcome, rows_out) = match &result {
            Ok(report) => (
                RowsOutcome::Ok,
                u64::try_from(usize::from(report.total)).unwrap_or(u64::MAX),
            ),
            Err(_) => (RowsOutcome::Refused, 0_u64),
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
}
