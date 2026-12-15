//! The `query` use case implementation, static collaborator environment, and ports bundle.

use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::types::{QueryUseCaseOutcome, QueryUseCasePoint};
use crate::application::pipeline::service::{PipelineEnv, PipelineParts, PipelineService};
use crate::application::pipeline::types::{CorpusQueryRequest, QueryReport};
use crate::domain::route::types::RequestHosts;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use core::fmt;
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_engine::{CrossFile, ProjectPopulation, Scan};
use ryo_language::LanguagePort;
use ryo_table::PackTables;

/// Static collaborator environment binding every port, engine service, and measurement kit for
/// [`QueryUseCaseImpl`].
pub trait QueryEnv: Send + Sync {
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
    /// Compatible-group rule loader port.
    type Load: LoadOutboundPort;
    /// Repository file corpus port.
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
    /// Measuring kit.
    type Instruments: Instruments + Clone;
}

/// Concrete collaborator ports supplied to [`QueryUseCaseImpl::new`].
pub struct QueryPorts<E: QueryEnv> {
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
}

impl<E: QueryEnv> fmt::Debug for QueryPorts<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(QueryPorts))
            .finish_non_exhaustive()
    }
}

impl<E: QueryEnv> PipelineEnv for QueryPorts<E> {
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

/// Implements [`QueryUseCase`] over an injected static [`QueryEnv`].
pub struct QueryUseCaseImpl<E: QueryEnv> {
    /// Owned nine-step execution pipeline and bounded session cache.
    pipeline: PipelineService<QueryPorts<E>>,
    /// Measuring kit recorded at the use-case boundary.
    instruments: E::Instruments,
}

impl<E: QueryEnv> QueryUseCaseImpl<E> {
    /// Builds a [`QueryUseCaseImpl`] from its injected ports and measurement kit.
    #[must_use = "invoke query() on the constructed QueryUseCaseImpl"]
    pub fn new(ports: QueryPorts<E>, instruments: E::Instruments) -> Self {
        let pipeline = PipelineService::new(PipelineParts {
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
        });
        Self {
            pipeline,
            instruments,
        }
    }
}

impl<E: QueryEnv> fmt::Debug for QueryUseCaseImpl<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(QueryUseCaseImpl))
            .finish_non_exhaustive()
    }
}

impl<E: QueryEnv> QueryUseCase for QueryUseCaseImpl<E> {
    fn query(&self, requests: Vec<CorpusQueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        let point = PointName::from(QueryUseCasePoint::Call);
        let start = self.instruments.enter(point);
        let answers = self
            .pipeline
            .execute(requests)
            .into_iter()
            .map(|result| result.map_err(QueryError::from))
            .collect();
        self.instruments
            .outcome(point, OutcomeName::from(QueryUseCaseOutcome::Completed));
        self.instruments.leave(start, &[]);
        answers
    }
}
