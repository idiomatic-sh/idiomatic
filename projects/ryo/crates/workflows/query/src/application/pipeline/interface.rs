//! The query pipeline contract.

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
