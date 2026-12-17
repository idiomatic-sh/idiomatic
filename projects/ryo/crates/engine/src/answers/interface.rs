//! Publication of materialized rows through a loan of one running worker.
use super::types::{
    AnswerPlace, AnswerWord, AnswerWords, AnswerWordsRead, CertifiedLocationContext, PathOrdinal,
    PublishAnswers,
};
use crate::scan::errors::FileRefusal;
use core::ops::Index;
use ryo_language::author::types::{SourcePath, ToolMessage};
use ryo_operators::run::interface::RunServicePort;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextCount;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::{ByteSpan, CellWord};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Policy selected once for file-local and cross-file publication.
pub trait AnswersServicePort: Send + Sync {
    /// Borrow the worker and its source dictionary for one publication.
    type Session<'a, S, R, L>: AnswersSessionServicePort<Store = S>
        + From<(&'a Self, &'a mut R, &'a L)>
    where
        Self: 'a,
        S: WorkerTablesServicePort + 'a,
        R: RunServicePort<S> + 'a,
        L: Index<TextId, Output = [u8]> + 'a,
        for<'d> TextCount: From<&'d L>;
    /// Bind the worker and source locator for certified publication.
    type Locations<'a, S, R, L>: LocationsServicePort<Store = S>
        + From<(&'a Self, &'a mut R, &'a mut L)>
    where
        Self: 'a,
        S: WorkerTablesServicePort + 'a,
        R: RunServicePort<S> + 'a,
        L: FnMut(ByteSpan) -> AnswerPlace + 'a;

    /// Hold a shared dictionary lock across a decoding loop.
    /// Drop the guard before interning or publishing into the same dictionary.
    fn read<'a>(&self, words: &'a AnswerWords) -> AnswerWordsRead<'a>;
    /// Resolve a symbol spelling.
    fn text(&self, read: &AnswerWordsRead<'_>, cell: CellWord) -> AnswerWord;
    /// Resolve a repository path.
    fn path(&self, read: &AnswerWordsRead<'_>, cell: CellWord) -> AnswerWord;
    /// Intern a source spelling.
    ///
    /// # Errors
    /// Reject invalid UTF-8 and exhausted identifiers.
    fn intern_symbol(
        &self,
        words: &AnswerWords,
        bytes: TextBytes<'_>,
    ) -> Result<TextId, ToolMessage>;
    /// Record a source path.
    ///
    /// # Errors
    /// Reject exhausted identifiers.
    fn intern_path(
        &self,
        words: &AnswerWords,
        path: SourcePath<'_>,
    ) -> Result<PathOrdinal, ToolMessage>;
}

/// Publishes answers without exposing the worker's store.
pub trait AnswersSessionServicePort {
    /// Store owning the answer buffer.
    type Store: WorkerTablesServicePort;

    /// Resolve, deduplicate and pack retained rows in source order.
    ///
    /// # Errors
    ///
    /// Returns the refusal when a cell or path cannot be resolved.
    fn publish(
        &mut self,
        request: PublishAnswers<'_>,
    ) -> Result<<Self::Store as WorkerTablesServicePort>::Answers, FileRefusal>;
}

/// Direct publication from proved syntax positions.
pub trait LocationsServicePort {
    /// Store owning the resulting answer batch.
    type Store: WorkerTablesServicePort;
    /// Publish retained positions with their source locations.
    ///
    /// # Errors
    /// Reject paths outside this run or exhausted identifiers.
    fn publish_locations(
        &mut self,
        words: &AnswerWords,
        ctx: &CertifiedLocationContext<'_>,
    ) -> Result<<Self::Store as WorkerTablesServicePort>::Answers, FileRefusal>;
}
