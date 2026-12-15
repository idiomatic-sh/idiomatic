//! The query pipeline contract.

use crate::{
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, PathGlobsOutboundPort,
    RefusalOutboundPort, RequestHosts, SchedulerOutboundPort, SessionReportOutboundPort,
};
use instrumentation::Instruments;
use ryo_engine::{CrossFileServicePort, ProjectPopulation, ScanServicePort};
use ryo_language::LanguagePort;

use super::errors::PipelineError;
use super::types::{CheckedBatchResult, CorpusQueryRequest, QueryReport};
use crate::domain::admit::service::AdmissionGroups;
use crate::domain::answer_codec::{
    concepts::key_inputs::service::ProjectHasher, service::ScopeHasher,
};
use crate::domain::decode::concepts::batch_decode::service::SlotDecoder;
use crate::domain::route::{concepts::engine_plan::service::ShardPlanner, service::OverlayMerger};

/// Execute ordered batches using the collaborators and cache bound to this session.
pub trait PipelineServicePort: Send + Sync {
    /// Executes one batch of [`CorpusQueryRequest`]s through the nine-step pipeline.
    fn execute(&self, requests: Vec<CorpusQueryRequest>)
    -> Vec<Result<QueryReport, PipelineError>>;

    /// Executes one batch and invokes `before_publish` prior to persisting newly computed scopes,
    /// suppressing cache publication when the gate returns `Err`.
    fn execute_checked<G, E2>(
        &self,
        requests: Vec<CorpusQueryRequest>,
        before_publish: G,
    ) -> CheckedBatchResult<E2>
    where
        G: FnOnce() -> Result<(), E2> + Send,
        E2: Send;
}

/// Domain operations sharing the pipeline's measurement kit.
pub(crate) struct PipelineDomain<I> {
    /// Partition pending slots by their host relation schema.
    pub(crate) groups: AdmissionGroups<I>,
    /// Merge disk and supplied sources before assigning file identifiers.
    pub(crate) overlays: OverlayMerger<I>,
    /// Assign selected files to executable scan shards.
    pub(crate) shard_planner: ShardPlanner<I>,
    /// Decode file and closed answers for one slot.
    pub(crate) slot_decoder: SlotDecoder<I>,
    /// Hashes request project inputs into the key seed.
    pub(crate) projects: ProjectHasher<I>,
    /// Derives the final kept scope key.
    pub(crate) scopes: ScopeHasher<I>,
}

/// Collaborator environment binding all static ports, engine services, and measurement kit for
/// the query pipeline.
pub(crate) trait PipelineEnv: Send + Sync {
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

/// Dependencies owned by one pipeline session. No inbound request or workflow state is retained.
pub(crate) struct PipelineInputs<E: PipelineEnv> {
    /// Per-file scan engine.
    pub(crate) scan: E::Scan,
    /// Cross-file evaluation engine.
    pub(crate) cross_file: E::CrossFile,
    /// Linked languages.
    pub(crate) language: E::Language,
    /// Compatible-group rule loader.
    pub(crate) load: E::Load,
    /// Repository file corpus.
    pub(crate) corpus: E::Corpus,
    /// Path glob matcher.
    pub(crate) path_globs: E::PathGlobs,
    /// Cross-run cache port.
    pub(crate) cache: E::Cache,
    /// Per-round tally reporter.
    pub(crate) session_report: E::SessionReport,
    /// Refused-query attribution port.
    pub(crate) refusal: E::Refusal,
    /// Worker scheduler.
    pub(crate) scheduler: E::Scheduler,
    /// Measuring kit.
    pub(crate) instruments: E::Instruments,
}
