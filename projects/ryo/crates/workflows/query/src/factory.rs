//! Construct query sessions from the caller's dependencies.

use crate::application::pipeline::{
    self,
    interface::{PipelineDomain, PipelineServicePort},
    types::UnclaimedPolicy,
};
use crate::domain::admit::service::AdmissionGroups;
use crate::domain::answer_codec::{
    concepts::key_inputs::service::ProjectHasher, service::ScopeHasher,
};
use crate::domain::decode::{concepts::batch_decode::service::SlotDecoder, service::RowProjector};
use crate::domain::route::{concepts::engine_plan::service::ShardPlanner, service::OverlayMerger};
use crate::inbound::use_cases::{
    query::{self, interface::QueryUseCase},
    rows::{self, interface::RowsUseCase},
};
use crate::{
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, MemoryOutboundPort,
    PathGlobsOutboundPort, QueryHeadingsOutboundPort, RefusalOutboundPort, RequestHosts,
    SchedulerOutboundPort, SessionReportOutboundPort,
};
use core::fmt;
use instrumentation::Instruments;
use ryo_engine::{CrossFile, ProjectPopulation, RowKeeping, Scan};
use ryo_language::LanguagePort;
use ryo_table::PackTables;

/// Supply the dependencies for one workflow or pipeline.
///
/// The implementation remains private.
///
/// ```compile_fail,E0603
/// use ryo_query::application::pipeline::service::PipelineService;
/// ```
#[must_use = "select the operation to construct"]
pub const fn new<T>(inputs: T) -> Query<T> {
    Query { inputs }
}

/// Caller-supplied construction inputs for a single operation.
#[derive(Debug)]
pub struct Query<T> {
    /// The dependencies for this operation.
    inputs: T,
}

/// Collaborator environment binding all static ports, engine services, and measurement kit for
/// the query pipeline.
pub trait PipelineEnv: Send + Sync {
    /// Cross-file execution engine.
    type CrossFile: CrossFile<Host = RequestHosts, Instruments = Self::Instruments>;
    /// Per-file scan engine sharing the same table store and project population type.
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

impl<E: PipelineEnv> fmt::Debug for PipelineParts<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(PipelineParts))
            .finish_non_exhaustive()
    }
}

impl<E: PipelineEnv> Query<(PipelineParts<E>, RowKeeping, UnclaimedPolicy)> {
    /// Bind one reusable pipeline with explicit row and unclaimed-file policies.
    #[must_use = "execute batches with this pipeline"]
    pub fn pipeline(self) -> impl PipelineServicePort {
        let (parts, keeping, policy) = self.inputs;
        let domain = PipelineDomain {
            groups: AdmissionGroups::new(parts.instruments.clone()),
            overlays: OverlayMerger::new(parts.instruments.clone()),
            shard_planner: ShardPlanner::new(parts.instruments.clone()),
            slot_decoder: SlotDecoder::new(parts.instruments.clone()),
            projects: ProjectHasher::new(parts.instruments.clone()),
            scopes: ScopeHasher::new(parts.instruments.clone()),
        };
        pipeline::factory::new(parts, domain, keeping, policy)
    }
}

/// Static collaborator environment binding every port, engine service, and measurement kit for
/// [`QueryUseCase`].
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

/// Caller-selected ports for the standard findings pipeline.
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

impl<E: QueryEnv> Query<(QueryPorts<E>, E::Instruments)> {
    /// Build the findings pipeline with one row per key and ignore unclaimed files.
    #[must_use = "bind the resulting pipeline to the query use case"]
    pub fn bind_pipeline(self) -> Query<(impl PipelineServicePort, E::Instruments)> {
        let (ports, instruments) = self.inputs;
        let dependencies = PipelineParts::<QueryPorts<E>> {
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
        };
        let pipeline =
            new((dependencies, RowKeeping::OnePerKey, UnclaimedPolicy::Ignore)).pipeline();
        new((pipeline, instruments))
    }
}

impl<P: PipelineServicePort, I: Instruments> Query<(P, I)> {
    /// Execute queries with the supplied pipeline and recorder.
    #[must_use = "invoke the constructed query use case"]
    pub fn query(self) -> impl QueryUseCase {
        let (pipeline, instruments) = self.inputs;
        query::factory::new(pipeline, instruments)
    }
}

/// Static collaborator environment binding every port, engine service, memory probe, headings
/// checker, and measurement kit for [`RowsUseCase`].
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

/// Caller-selected ports for the standard rows pipeline.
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

impl<E: RowsEnv> Query<(RowsPorts<E>, E::Instruments)> {
    /// Build the table pipeline with every row retained and unclaimed files reported.
    #[must_use = "bind the resulting pipeline to the rows use case"]
    pub fn bind_pipeline(
        self,
    ) -> Query<(
        impl PipelineServicePort,
        E::Memory,
        E::Headings,
        E::Instruments,
    )> {
        let (ports, instruments) = self.inputs;
        let dependencies = PipelineParts::<RowsPorts<E>> {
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
        };
        let pipeline =
            new((dependencies, RowKeeping::EveryRow, UnclaimedPolicy::Report)).pipeline();
        new((pipeline, ports.memory, ports.headings, instruments))
    }
}

impl<P, M, H, I> Query<(P, M, H, I)>
where
    P: PipelineServicePort,
    M: MemoryOutboundPort,
    H: QueryHeadingsOutboundPort,
    I: Instruments,
{
    /// Bind the supplied pipeline to memory checks and table projection.
    #[must_use = "invoke the constructed rows use case"]
    pub fn rows(self) -> impl RowsUseCase {
        let (pipeline, memory, headings, instruments) = self.inputs;
        let projector = RowProjector::new(instruments.clone());
        rows::factory::new(pipeline, memory, headings, projector, instruments)
    }
}

impl<M, I> Query<(M, crate::MemoryBytes, I)>
where
    M: MemoryOutboundPort,
    I: Instruments,
{
    /// Check resident memory against the cap captured by the caller for this run.
    ///
    /// The implementation stays private to the query workflow.
    ///
    /// ```compile_fail,E0603
    /// use ryo_query::application::budget::service::BudgetService;
    /// ```
    #[must_use = "Supply this budget to the cross-file engine."]
    pub fn budget(self) -> impl ryo_engine::RuleBudget {
        let (memory, limit, kit) = self.inputs;
        crate::application::budget::factory::new(memory, limit, kit)
    }
}

impl<S: SchedulerOutboundPort, I: Instruments> Query<(S, I)> {
    /// Dispatch the engine's cross-file jobs through the selected scheduler and recorder.
    ///
    /// The concrete service stays inside this workflow.
    ///
    /// ```compile_fail,E0603
    /// use ryo_query::application::spread::service::SpreadService;
    /// ```
    #[must_use = "Supply this spread to the cross-file engine."]
    pub fn spread<T>(self) -> impl ryo_engine::CrossFileSpread<T>
    where
        T: ryo_table::Tables,
    {
        let (scheduler, instruments) = self.inputs;
        crate::application::spread::factory::new(scheduler, instruments)
    }
}
