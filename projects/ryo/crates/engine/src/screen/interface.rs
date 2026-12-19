//! Screen contract and per-file lending handle trait.
use ryo_symbols::lookup::types::TextCount;

use super::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenRequirements,
    ScreenScratch, ScreenTarget, ScreenWord, Screens, Verdict,
};
use crate::screen::types::ScreenText;
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_tree::tree_read::types::{FileColumns, KindsPresent, Presence};
use std::borrow::Cow;

/// Prepares shared screens on the call owner and screens each file in two passes.
pub trait ScreenServicePort: Send + Sync {
    /// Recorder instrumenting screen preparation, passes, and root checks.
    type Recorder: Instruments;

    /// Shared instrumentation recorder bound into this screen service.
    fn instruments(&self) -> &Self::Recorder;

    /// Bind the target language's identifier classifier before preparing shared immutable screens.
    type Preparation<'a, W>: From<(&'a Self, &'a W)> + ScreenPreparationServicePort
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;

    /// File-end maintenance bound to the same worker buffers.
    type Cleanup<'a>: From<(&'a Self, &'a mut ScreenScratch)> + ScreenCleanupServicePort
    where
        Self: 'a;
    /// A single borrowed file and its exclusive worker buffers.
    type Session<'a, F>: From<(&'a Self, &'a F, &'a mut ScreenScratch)> + ScreenSessionServicePort
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

/// Prepares shared immutable screens using a bound identifier classifier.
pub trait ScreenPreparationServicePort {
    /// Expands each distinct admitted rule through `bound` and prepares shared immutable screens.
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut Dictionary,
    ) -> Screens;
}

/// Runs the selected pass on a bound file.
pub trait ScreenSessionServicePort {
    /// First per-file pass before fact filling: reads only tree kinds, fields, and words.
    fn contents(&mut self, screens: &Screens, bindings: &[BindingNumber], verdicts: &mut [Verdict]);

    /// Second per-file pass after fact filling: preserves early skips and evaluates witnesses.
    fn checks(&mut self, screens: &Screens, bindings: &[BindingNumber], verdicts: &mut [Verdict]);
}

/// The file being screened, so the screen reads one file in place without knowing how it was filled.
pub trait ScreenFileServicePort {
    /// The reader of a filled relation, lent in place, so no column is copied.
    type Reader<'r>: TableColumns + Copy
    where
        Self: 'r;

    /// The file's syntax tree.
    fn tree(&self) -> &FileColumns;

    /// Ask the file worker whether a requested grammar kind occurs.
    fn intersects(&self, kinds: &KindsPresent) -> Presence;

    /// The file's bytes, for text tests.
    fn source(&self) -> ByteSlice<'_>;

    /// The file's path, for path globs and captured paths.
    fn path(&self) -> SourcePath<'_>;

    /// Whether the language read the file whole or recovered its tree from syntax errors.
    fn parse(&self) -> ParseRecovery;

    /// One word per tree position, when a rule asked for words.
    fn words(&self) -> PositionWords<'_>;

    /// Which projections the language says are complete.
    fn complete(&self) -> Completeness;

    /// The relations read only in part in this file, whatever the cause; never fills.
    fn read_in_part(&self) -> Cow<'_, [Relation]>;

    /// Whether a relation has rows, without filling it.
    fn rows_known(&self, relation: Relation) -> RowsKnown;

    /// The filled relation: fills it on the first ask, then lends it in place.
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>>;

    /// Lends an already filled word column in order, returning Unknown if unavailable.
    fn word_column(
        &self,
        relation: Relation,
        column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>>;

    /// Lends a word's bytes, retaining a dictionary borrow until the view drops.
    fn word_text(&self, word: TextId) -> ScreenText<'_>;

    /// The current file's field-code vocabulary resolving field presence for this tree.
    fn field_words(&self) -> &[CellWord];

    /// Ordinary dictionary identity for literal membership and indexed positions.
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup;

    /// Whether the installed projection at this binding and crossing reads its origin domain.
    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand;
}

/// Release file-local screen resources before reusing a worker.
pub trait ScreenCleanupServicePort {
    /// Clears cached pattern verdicts whose subject `TextId` lies at or above `base_count`,
    /// keeping allocated capacity and base-dictionary hits intact.
    fn clear_ephemeral_words(&mut self, base_count: TextCount);

    /// Releases per-file witness indexes, domain bitsets, and certified node masks immediately
    /// after file evaluation, shrinking oversized buffers back to soft caps.
    fn end_file_and_shrink(&mut self);
}
