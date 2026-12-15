//! Pipeline construction inputs and instrumentation vocabulary for the `query` use case boundary.
use super::constants::{OUTCOME_COMPLETED, POINT_QUERY_CALL};
use crate::{
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, PathGlobsOutboundPort,
    RefusalOutboundPort, RequestHosts, SchedulerOutboundPort, SessionReportOutboundPort,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_engine::{CrossFileServicePort, ProjectPopulation, ScanServicePort};
use ryo_language::LanguagePort;

/// Measuring points recorded directly at the `query` use-case boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryUseCasePoint {
    /// Entry/exit around `QueryUseCase::query`.
    Call,
}

impl From<QueryUseCasePoint> for PointName {
    fn from(value: QueryUseCasePoint) -> Self {
        match value {
            QueryUseCasePoint::Call => const { instrumentation::point_literal(POINT_QUERY_CALL) },
        }
    }
}

/// Outcomes recorded at [`QueryUseCasePoint::Call`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryUseCaseOutcome {
    /// Batch completed and returned ordered slot answers.
    Completed,
}

impl From<QueryUseCaseOutcome> for OutcomeName {
    fn from(value: QueryUseCaseOutcome) -> Self {
        match value {
            QueryUseCaseOutcome::Completed => {
                const { instrumentation::outcome_literal(OUTCOME_COMPLETED) }
            }
        }
    }
}

/// Collaborator environment binding all static ports, engine services, and measurement kit for
/// the query pipeline.
pub trait PipelineEnv: Send + Sync {
    /// Cross-file execution engine.
    type CrossFile: CrossFileServicePort<Host = RequestHosts, Instruments = Self::Instruments>;
    /// Per-file scan engine sharing the same table store and project population type.
    type Scan: ScanServicePort<
            Instruments = Self::Instruments,
            Store = <Self::CrossFile as CrossFileServicePort>::Store,
            Host = RequestHosts,
            Project = ProjectPopulation<
                <Self::CrossFile as CrossFileServicePort>::Stores,
                <Self::CrossFile as CrossFileServicePort>::Instruments,
                <Self::CrossFile as CrossFileServicePort>::Symbols,
                <Self::CrossFile as CrossFileServicePort>::Projector,
                <Self::CrossFile as CrossFileServicePort>::Dictionaries,
            >,
        >;
    /// Linked languages port.
    type Language: LanguagePort<Instruments = Self::Instruments>;
    /// Rule-group loading port.
    type Load: LoadOutboundPort;
    /// Repository file corpus port.
    type Corpus: CorpusOutboundPort;
    /// Path glob compiler and matcher port.
    type PathGlobs: PathGlobsOutboundPort;
    /// Persistent cross-run findings cache port.
    type Cache: CacheOutboundPort;
    /// Round measurement tally sink port.
    type SessionReport: SessionReportOutboundPort;
    /// Refused-query span attribution port.
    type Refusal: RefusalOutboundPort;
    /// Worker pool scheduler port.
    type Scheduler: SchedulerOutboundPort;
    /// Measuring kit.
    type Instruments: Instruments;
}

/// The caller-selected dependencies for one query pipeline.
pub struct PipelineParts<E: PipelineEnv> {
    /// Per-file scan engine.
    pub scan: E::Scan,
    /// Cross-file evaluation engine.
    pub cross_file: E::CrossFile,
    /// Linked languages.
    pub language: E::Language,
    /// Compatible-group rule loader.
    pub load: E::Load,
    /// Repository file corpus.
    pub corpus: E::Corpus,
    /// Path glob matcher.
    pub path_globs: E::PathGlobs,
    /// Cross-run cache port.
    pub cache: E::Cache,
    /// Per-round tally reporter.
    pub session_report: E::SessionReport,
    /// Refused-query attribution port.
    pub refusal: E::Refusal,
    /// Worker scheduler.
    pub scheduler: E::Scheduler,
    /// Measuring kit.
    pub instruments: E::Instruments,
}

impl<E: PipelineEnv> Debug for PipelineParts<E> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(PipelineParts))
            .finish_non_exhaustive()
    }
}
