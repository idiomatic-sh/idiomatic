//! The query pipeline contract.

use super::errors::PipelineError;
use super::types::{
    AdmittedSlot, BatchCounters, CheckedBatchResult, CorpusQueryRequest, ExecutedSlotReport,
    LoadedGroupState, PipelineReport, SlotProjectInit,
};
use crate::domain::route::concepts::engine_plan::types::PreparedLanguage;
use crate::outbound::session_report::types::SessionReportText;
use ryo_engine::source_read::interface::SourceReadServicePort;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;

/// Execute ordered batches using the collaborators and cache bound to this session.
pub(crate) trait PipelineServicePort: Send + Sync {
    /// Compiled path-glob matcher type produced by the bound globs port.
    type Globs;

    /// Per-call gated execution handle binding a pre-publish gate closure.
    type Checked<'a, G, E2>: From<(&'a Self, G)> + CheckedPipelineServicePort<E2>
    where
        Self: 'a,
        G: FnOnce() -> Result<(), E2> + Send + 'a,
        E2: Send + 'a;

    /// Per-slot project and source reader bound to this pipeline's corpus and answer codec.
    type SlotProject<'a>: From<(&'a Self, SlotProjectInit<'a>)>
        + FileProjectServicePort
        + SourceReadServicePort
        + SlotProjectServicePort<Self::Globs>
    where
        Self: 'a;

    /// Source-word classifier reader bound to a linked language or fallback classifier.
    type SourceWords: SourceWordsServicePort + Send + Sync;

    /// Executes one batch of [`CorpusQueryRequest`]s through the nine-step pipeline.
    fn execute(
        &self,
        requests: Vec<CorpusQueryRequest>,
    ) -> Vec<Result<PipelineReport, PipelineError>>;

    /// Builds a source-word classifier reader for the given linked language index, or the default fallback.
    fn build_source_words(&self, language: Option<LanguageNumber>) -> Self::SourceWords;

    /// Returns the cumulative session report line produced by the bound session reporter, if any.
    fn session_report(&self) -> Option<SessionReportText>;
}

/// Borrowed gated execution handle invoking a caller-selected pre-publish check before cache keep.
pub(crate) trait CheckedPipelineServicePort<E2> {
    /// Executes one batch and runs the bound gate before persisting newly computed scopes.
    fn execute_checked(
        self,
        requests: Vec<CorpusQueryRequest>,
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
