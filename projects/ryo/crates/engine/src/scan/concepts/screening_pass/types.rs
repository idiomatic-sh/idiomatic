//! Public `ScreenedFile`, `ScreenedRule`, `FileLend`, and internal screening-pass state types.
use crate::file_visit::types::{GroupKey, PreparedGroup};
use crate::scan::concepts::file_inputs::types::{FileInputs, ProviderLoan, RunWordsView};
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;
use crate::scan::errors::FileRefusal;
use crate::scan::types::BindingPlace;
use crate::scan::types::{FileBytes, FileLanguage, HostSource, ScanFile};
use crate::screen::types::{Completeness, ParseRecovery, PositionWords, Verdict};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::types::FileCompleteness;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::FileColumns;
use std::collections::BTreeMap;

/// Screening verdict assigned to one enabled binding of a visited file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenedRule {
    /// Canonical binding place in `ScanInputs.bindings`.
    pub binding: BindingPlace,
    /// Two-pass screening verdict.
    pub verdict: Verdict,
}

/// Ordered screening verdicts produced for every enabled binding of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenedFile(Vec<ScreenedRule>);

/// Reusable per-file buffer of projected dictionary [`ryo_symbols::lookup::types::TextId`] words.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PositionWordBuffer(pub Vec<ryo_symbols::lookup::types::TextId>);

impl core::ops::Deref for PositionWordBuffer {
    type Target = Vec<ryo_symbols::lookup::types::TextId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PositionWordBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[ryo_symbols::lookup::types::TextId]> for PositionWordBuffer {
    fn as_ref(&self) -> &[ryo_symbols::lookup::types::TextId] {
        &self.0
    }
}

impl From<Vec<ryo_symbols::lookup::types::TextId>> for PositionWordBuffer {
    fn from(value: Vec<ryo_symbols::lookup::types::TextId>) -> Self {
        Self(value)
    }
}

impl IntoIterator for PositionWordBuffer {
    type Item = ryo_symbols::lookup::types::TextId;
    type IntoIter = std::vec::IntoIter<ryo_symbols::lookup::types::TextId>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl PartialEq<Vec<ryo_symbols::lookup::types::TextId>> for PositionWordBuffer {
    fn eq(&self, other: &Vec<ryo_symbols::lookup::types::TextId>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[ryo_symbols::lookup::types::TextId]> for PositionWordBuffer {
    fn eq(&self, other: &[ryo_symbols::lookup::types::TextId]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[ryo_symbols::lookup::types::TextId; N]> for PositionWordBuffer {
    fn eq(&self, other: &[ryo_symbols::lookup::types::TextId; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl From<Vec<ScreenedRule>> for ScreenedFile {
    fn from(rules: Vec<ScreenedRule>) -> Self {
        Self(rules)
    }
}

impl AsRef<[ScreenedRule]> for ScreenedFile {
    fn as_ref(&self) -> &[ScreenedRule] {
        &self.0
    }
}

/// Borrowed fields of a walked file lent into [`super::interface::ScreeningPassServicePort`].
pub struct LentWalk<'l, 'a, F> {
    /// Finished file tree written by the walk.
    pub tree: &'a FileColumns,
    /// Per-element token words (`NO_SYMBOL` for non-leaves or omitted kinds).
    pub words: &'a [Symbol],
    /// Per-file dictionary for catalog fills and concrete renders.
    pub fact_words: &'l mut Dictionary,
    /// Independent per-file dictionary for named relation rows.
    pub named_words: &'l mut Dictionary,
    /// Field names of the language's tree vocabulary.
    pub fields: &'a FieldNames,
    /// Syntax and lexical completeness of the walk.
    pub completeness: FileCompleteness,
    /// Per-file notes written when requested.
    pub notes: &'a Bytes,
    /// Concrete fact source for filling, rendering, and named reads.
    pub facts: &'l mut F,
    /// Lent per-file symbol arena.
    pub symbols: &'l mut Symbols,
}

/// Language lend passed into [`super::interface::ScreeningPassServicePort`].
pub enum FileLend<'l, 'a, F> {
    /// Language's walked file and symbol arena borrowed inside `TypedReader::visit`.
    Lent(LentWalk<'l, 'a, F>),
    /// No language lend (unclaimed file, failed read, or notes-only path).
    NotLent,
}

/// Whether per-position word projection looks up existing dictionary entries only or interns unseen tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordProjectionMode {
    /// Lookup-only (`dict.find`): maps unseen tokens to `TextId(0)` without growing `Dictionary`.
    FindOnly,
    /// Interns unseen tokens into `Dictionary` for pattern predicates (`TextMatching`/`SyntaxMatches`).
    Intern,
}

/// Current projection state of `core.position_words` for the active group on this file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WordProjectionState {
    /// Position words have not been projected for this group yet.
    NotProjected,
    /// Projected in lookup-only (`dict.find`) mode.
    FindOnly,
    /// Projected with full `dict.intern`.
    Interned,
}

/// Whether the active language uses static fixed field words or per-file field words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldVocabulary {
    /// Field codes are fixed across every file of the language.
    Fixed,
    /// Field codes vary per file and must be interned per visit.
    PerFile,
}

/// Extracted parse recovery and projection completeness of a [`FileLend`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LendState {
    /// Syntax parse recovery classification.
    pub parse: ParseRecovery,
    /// Projection completeness flags for contents screening.
    pub completeness: Completeness,
}

/// Read-only per-file parameters shared across groups screened by `ScreeningPassService`.
pub(crate) struct GroupScreenContext<'a> {
    /// File request being scanned.
    pub file: &'a ScanFile<'a>,
    /// Raw file source bytes (or empty when unreadable/missing).
    pub source_bytes: FileBytes<'a>,
    /// Completeness and recovery classification of the lend.
    pub lend_state: LendState,
    /// Producing language name.
    pub language_name: &'a LanguageName,
}

/// Static per-group projection inputs shared between `contents` and `checks` passes.
pub(crate) struct GroupViewInputs<'a, T> {
    /// Language used to resolve lazy facts.
    pub language_name: &'a LanguageName,
    /// Visited file ID.
    pub file_id: FileId,
    /// Visited repository path.
    pub path: SourcePath<'a>,
    /// File source bytes.
    pub source: FileBytes<'a>,
    /// Extracted lend completeness state.
    pub lend_state: LendState,
    /// Projected per-position words (`NotProjected` when empty or not requested).
    pub position_words: PositionWords<'a>,
    /// Prepared group.
    pub group: &'a PreparedGroup,
    /// Captured static catalog snapshot.
    pub catalog: &'a CatalogSnapshot,
    /// Active field words slice.
    pub field_words: &'a [CellWord],
    /// Whether field words are fixed or per-file.
    pub vocab: FieldVocabulary,
    /// Host tables keyed by [`HostSource`].
    pub hosted: &'a BTreeMap<HostSource, Result<T, FileRefusal>>,
    /// Language classification of the visited file.
    pub file_language: FileLanguage,
}

/// Source bytes and projection mode requested for pre-fill position word projection.
#[derive(Clone, Copy, Debug)]
pub struct WordProjectionRequest<'a> {
    /// Raw source bytes of the current file.
    pub source_bytes: FileBytes<'a>,
    /// Whether unseen tokens are lookup-only or interned.
    pub mode: WordProjectionMode,
}

/// Vocabulary and word projection state prepared for one group's screening pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroupProjectionState {
    /// Whether grammar field codes are fixed or per-file.
    pub vocab: FieldVocabulary,
    /// Current projection state of per-position token words.
    pub word_state: WordProjectionState,
}

/// Borrowed file inputs and verdict slots passed to a group's screening passes.
pub(super) struct GroupScreenRequest<'a> {
    /// Group under consideration.
    pub key: GroupKey,
    /// Read-only file metadata.
    pub ctx: &'a GroupScreenContext<'a>,
    /// Binding and rule order.
    pub entries: &'a [GroupRuleEntry],
    /// Dense binding sequence.
    pub binding_nums: &'a [BindingNumber],
    /// Current decisions, refined by each check.
    pub verdicts: &'a mut [Verdict],
    /// Projection state of the token vocabulary at contents time.
    pub projection: GroupProjectionState,
}

/// Lent tree, run dictionary view, and provider loan extracted for checks screening.
pub(super) struct CheckFileLoan<'l, F> {
    /// Active syntax tree (`empty_tree` when no file was lent).
    pub tree: &'l FileColumns,
    /// Borrowed or mutable run dictionary view.
    pub words: RunWordsView<'l>,
    /// Lazy fact provider loan (or `Absent`).
    pub provider: ProviderLoan<'l, F>,
}

/// Crate-internal wrapper for assembling [`FileInputs`] from private screening-pass views.
pub(super) struct ScreenedFileInputs<'a, S: Tables>(pub(super) FileInputs<'a, S>);
