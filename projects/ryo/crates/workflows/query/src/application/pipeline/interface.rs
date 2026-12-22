//! The query pipeline contract.

use super::concepts::slot_observer::interface::SlotObserverSessionServicePort;
use super::errors::PipelineError;
use super::types::QuerySession;
use super::types::{
    AdmittedSlot, BatchCounters, CheckedBatchResult, CorpusQueryRequests, ExecutedSlotReport,
    LoadedGroupState, SourceWordsLanguage,
};
use crate::domain::route::concepts::engine_plan::types::PreparedLanguage;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{BuildIdentityLookup, CachePersistence, Kept};
use crate::outbound::session_report::types::FormattedSessionReport;
use instrumentation::Instruments;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;

/// The session owns program reuse, per-request defaults and round accounting.
pub(crate) trait PipelineServicePort: Send + Sync {
    /// Session instrumentation.
    type Kit: Instruments;
    /// Transfer the bounded state without cloning caches or the recording kit.
    fn into_session(self) -> QuerySession<Self::Kit>;
}

/// Execute ordered batches using the collaborators and cache bound to this session.
pub(crate) trait BatchServicePort: Send + Sync {
    /// Session controller shared across batches.
    type Controller: PipelineServicePort;
    /// Compiled path-glob matcher type produced by the bound globs port.
    type Globs;

    /// Per-call gated execution handle binding a pre-publish gate closure.
    type Checked<'a, G, E2>: From<(&'a Self, G)> + CheckedPipelineServicePort<E2>
    where
        Self: 'a,
        G: FnOnce() -> Result<(), E2> + Send + 'a,
        E2: Send + 'a;

    /// Per-slot execution reader coordinating population, scan, cross-file evaluation, and decoding.
    type SlotProject<'a, O>: From<(&'a Self, O)> + SlotProjectServicePort<Self::Globs>
    where
        Self: 'a,
        O: SlotObserverSessionServicePort + 'a;

    /// Source-word classifier reader bound to a linked language or fallback classifier.
    type SourceWords: SourceWordsServicePort + Send + Sync;

    /// Builds a source-word classifier reader for the given linked language index, or the default fallback.
    fn build_source_words(&self, language: SourceWordsLanguage) -> Self::SourceWords;

    /// Returns the cumulative session report line produced by the bound session reporter, if any.
    fn session_report(&self) -> FormattedSessionReport;

    /// Reports whether the bound findings cache retains entries or discards writes.
    fn cache_persistence(&self) -> CachePersistence;

    /// Reads the current findings snapshot directly from the bound cache adapter.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError`] when the underlying cache store cannot be read or identified.
    fn cache_read(&self) -> Result<Kept, CacheError>;

    /// Merges `updates` into the bound findings cache adapter.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError`] when the underlying cache store cannot be written or identified.
    fn cache_keep(&self, updates: &Kept) -> Result<(), CacheError>;

    /// Returns the resolved binary build identity scoping the bound cache adapter.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError::Unidentified`] when a file-backed store's build identity failed.
    fn cache_build_identity(&self) -> Result<BuildIdentityLookup, CacheError>;

    /// Verifies that the configured worker scheduler initializes and executes work cleanly.
    ///
    /// # Errors
    ///
    /// Returns [`PipelineError::Execution`] if the scheduler is unavailable or fails to dispatch.
    fn verify_scheduler(&self) -> Result<(), PipelineError>;
}

/// Borrowed gated execution handle invoking a caller-selected pre-publish check before cache keep.
pub(crate) trait CheckedPipelineServicePort<E2> {
    /// Executes one batch and runs the bound gate before persisting newly computed scopes.
    fn execute_checked(
        self,
        requests: CorpusQueryRequests,
    ) -> CheckedBatchResult<PipelineError, E2>;
}

/// Per-slot execution handle coordinating population, parallel scan, cross-file evaluation, and decoding.
pub(crate) trait SlotProjectServicePort<G> {
    /// Runs phases 4 through 7 for `slot` with its resident `loaded` programs.
    ///
    /// # Errors
    ///
    /// Returns [`PipelineError`] if scanning, cross-file evaluation, or decoding fails.
    fn execute_slot(
        &mut self,
        slot: &AdmittedSlot<G>,
        loaded: &LoadedGroupState,
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
    ) -> Result<ExecutedSlotReport, PipelineError>;
}
