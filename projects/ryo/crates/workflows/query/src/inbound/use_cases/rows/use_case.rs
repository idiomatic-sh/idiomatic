//! The `rows` use case implementation, static collaborator environment, and ports bundle.

use super::constants::EMPTY_PIPELINE_RESULT_MESSAGE;
use super::errors::RowsError;
use super::interface::RowsUseCase;
use super::service::{finish_report, plurality_of, prepare_request};
use super::types::{RowsCount, RowsOutcome, RowsPoint, RowsProjection, RunReport, RunRequest};
use crate::application::pipeline::service::{PipelineEnv, PipelineParts, PipelineService};
use crate::application::pipeline::types::{Port, UnclaimedPolicy};
use crate::domain::route::types::RequestHosts;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::ReadFailure;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use core::fmt;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::{CrossFile, ProjectPopulation, RowKeeping, Scan};
use ryo_language::LanguagePort;
use ryo_plan::lower::types::RuleId;
use ryo_table::PackTables;

/// Static collaborator environment binding every port, engine service, memory probe, headings
/// checker, and measurement kit for [`RowsUseCaseImpl`].
pub trait RowsEnv: Send + Sync {
    /// Cross-file execution engine.
    type CrossFile: CrossFile<Host = RequestHosts, Instruments = Self::Instruments>;
    /// Per-file scan engine sharing store and project population types with `CrossFile`.
    type Scan: Scan<
            Instruments = Self::Instruments,
            Store = <Self::CrossFile as CrossFile>::Store,
            Host = RequestHosts,
            Project = ProjectPopulation<
                <<Self::CrossFile as CrossFile>::Store as PackTables>::Packed,
                <Self::CrossFile as CrossFile>::Instruments,
                <Self::CrossFile as CrossFile>::Symbols,
                <Self::CrossFile as CrossFile>::Projector,
            >,
        >;
    /// Linked languages port.
    type Language: LanguagePort<Instruments = Self::Instruments>;
    /// Rule-group loader port.
    type Load: LoadOutboundPort;
    /// Repository corpus port.
    type Corpus: CorpusOutboundPort;
    /// Path glob matcher port.
    type PathGlobs: PathGlobsOutboundPort;
    /// Cross-run findings cache port.
    type Cache: CacheOutboundPort;
    /// Per-round session tally sink port.
    type SessionReport: SessionReportOutboundPort;
    /// Refused-query span attribution port.
    type Refusal: RefusalOutboundPort;
    /// Worker scheduler port.
    type Scheduler: SchedulerOutboundPort;
    /// Host memory budget and resident-bytes probe.
    type Memory: MemoryOutboundPort;
    /// Ordered query projection headings resolver.
    type Headings: QueryHeadingsOutboundPort;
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

/// Implements [`RowsUseCase`] over [`PipelineService`], [`MemoryOutboundPort`], and [`QueryHeadingsOutboundPort`].
pub struct RowsUseCaseImpl<E: RowsEnv> {
    /// Underlying nine-step query execution pipeline.
    pipeline: PipelineService<RowsPorts<E>>,
    /// Memory budget and resident-bytes guard.
    memory: E::Memory,
    /// Shared dependencies of tabular request preparation and report projection.
    projection: RowsProjection<E::Headings, E::Instruments>,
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
            projection: RowsProjection {
                headings: ports.headings,
                projector: crate::domain::decode::service::RowProjector::new(instruments.clone()),
                instruments,
            },
        }
    }

    /// Probes resident memory against `budget`, returning [`RowsError::MemoryBudgetExceeded`] if
    /// over budget or [`RowsError::Io`] on a memory probe failure.
    fn check_memory_within(&self, budget: MemoryBytes, plans: &[RuleId]) -> Result<(), RowsError> {
        let mem_point = PointName::from(RowsPoint::Memory);
        let mem_start = self.projection.instruments.enter(mem_point);
        let probe = self.memory.resident_bytes();
        self.projection.instruments.leave(mem_start, &[]);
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
        let planned = prepare_request(&self.projection, &request, plurality)?;

        let mem_point = PointName::from(RowsPoint::Memory);
        let mem_start = self.projection.instruments.enter(mem_point);
        let budget_res = self.memory.budget();
        self.projection.instruments.leave(mem_start, &[]);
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

        Ok(finish_report(
            &self.projection,
            &planned.heading_names,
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
        let start = self.projection.instruments.enter(point);
        let queries_in = u64::try_from(request.queries.len()).unwrap_or(u64::MAX);
        let result = self.run_rows(request);
        let (outcome, rows_out) = match &result {
            Ok(report) => (
                RowsOutcome::Ok,
                u64::try_from(usize::from(report.total)).unwrap_or(u64::MAX),
            ),
            Err(_) => (RowsOutcome::Refused, 0_u64),
        };
        self.projection
            .instruments
            .outcome(point, OutcomeName::from(outcome));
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
        self.projection.instruments.leave(start, &counts);
        result
    }
}
