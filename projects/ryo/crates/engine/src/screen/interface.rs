//! Screen contract and per-file lending handle trait.

use super::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenRequirements,
    ScreenScratch, ScreenTarget, ScreenWord, Screens, Verdict, WordMatch, WordScan,
};
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{FrontierPlace, RuleOrdinal};
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::{table::{types::CellWord, schema::ColumnNumber}, table_columns::interface::TableColumnsServicePort as TableColumns};
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;

/// Prepares shared screens on the call owner and screens each file in two passes.
pub trait Screen: Send + Sync {
    /// Expands each distinct admitted rule through `bound` and prepares shared immutable screens.
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Screens;

    /// First per-file pass before fact filling: reads only tree kinds, fields, and words.
    fn contents<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile;

    /// Second per-file pass after fact filling: preserves early skips and evaluates witnesses.
    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile;
}

/// The file being screened, so the screen reads one file in place without knowing how it was filled.
pub trait ScreenFile {
    /// The tree type; static, so no tree call is virtual.


    /// The reader of a filled relation, lent in place, so no column is copied.
    type Reader<'r>: TableColumns + Copy
    where
        Self: 'r;

    /// The file's syntax tree.
    fn tree(&self) -> &ryo_tree::tree_read::types::FileColumns;

    /// Ask the file worker whether a requested grammar kind occurs.
    fn intersects(&self, kinds: &ryo_tree::tree_read::types::KindsPresent) -> ryo_tree::tree_read::types::Presence;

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
    fn read_in_part(&self) -> std::borrow::Cow<'_, [Relation]>;

    /// Whether a relation has rows, without filling it.
    fn rows_known(&self, relation: Relation) -> RowsKnown;

    /// The filled relation: fills it on the first ask, then lends it in place.
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>>;

    /// Scans one word column in place until `test` matches, without filling.
    fn any_word(
        &self,
        relation: Relation,
        column: ColumnNumber,
        test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan;

    /// The text of a word in the worker's dictionary, scoped to the closure.
    fn test_text(
        &self,
        word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch;

    /// The current file's field-code vocabulary resolving field presence for this tree.
    fn field_words(&self) -> &[CellWord];

    /// Ordinary dictionary identity for literal membership and indexed positions.
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup;

    /// Whether the installed projection at this binding and crossing reads its origin domain.
    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand;
}
