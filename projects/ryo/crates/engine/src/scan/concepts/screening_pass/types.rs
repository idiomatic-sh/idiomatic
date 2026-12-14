//! Public `ScreenedFile`, `ScreenedRule`, `FileLend`, and internal screening-pass state types.

use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::types::LentProvider;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, HostSource, ScanFile};
use crate::screen::types::{Completeness, ParseRecovery, Verdict};
use core::fmt;
use ryo_language::{Bytes, FieldNames, FileCompleteness, SourcePath, Symbols};
use ryo_operators::FileBuffers;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::{cells::types::FileId, description::types::LanguageName, terms::types::Symbol};
use ryo_symbols::{Dictionary, TextId};
use ryo_table::{CellWord, Tables};
use ryo_tree::FileTree;
use std::cell::RefCell;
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

/// Borrowed fields of a walked file lent into [`super::interface::ScreeningPass::pass`].
pub struct LentWalk<'l, 'a, F, I> {
    /// Finished file tree written by the walk.
    pub tree: &'a FileTree<I>,
    /// Per-element token words (`NO_SYMBOL` for non-leaves or omitted kinds).
    pub words: &'a [Symbol],
    /// Per-file dictionary for catalog fills and concrete renders.
    pub fact_words: &'l mut Dictionary<I>,
    /// Independent per-file dictionary for named relation rows.
    pub named_words: &'l mut Dictionary<I>,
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

impl<F, I> fmt::Debug for LentWalk<'_, '_, F, I>
where
    I: instrumentation::Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LentWalk))
            .field(stringify!(fields), &self.fields)
            .field(stringify!(completeness), &self.completeness)
            .finish_non_exhaustive()
    }
}

/// Language lend passed into [`super::interface::ScreeningPass::pass`].
pub enum FileLend<'l, 'a, F, I> {
    /// Language's walked file and symbol arena borrowed inside `TypedReader::visit`.
    Lent(LentWalk<'l, 'a, F, I>),
    /// No language lend (unclaimed file, failed read, or notes-only path).
    NotLent,
}

impl<F, I> fmt::Debug for FileLend<'_, '_, F, I>
where
    I: instrumentation::Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lent(walk) => f.debug_tuple(stringify!(Lent)).field(walk).finish(),
            Self::NotLent => f.write_str(stringify!(NotLent)),
        }
    }
}

/// Whether per-position word projection looks up existing dictionary entries only or interns unseen tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WordProjectionMode {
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
pub(crate) enum FieldVocabulary {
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

/// Optional lazy fill handles wired into `FileInputs` during the post-fill checks pass.
pub(crate) struct LazyScreenHandles<'a, 'f, S, F, I>
where
    S: Tables,
    F: FactAccess<I>,
{
    /// Lent language provider for first-use catalog fills.
    pub provider: LentProvider<'a, 'f, F, I>,
    /// Mutable group buffers handle for first-use catalog fills.
    pub buffers: &'a RefCell<&'a mut FileBuffers<S>>,
}

/// Read-only per-file parameters shared across groups screened by `ScreeningPassService`.
pub(crate) struct GroupScreenContext<'a, P, O> {
    /// File request being scanned.
    pub file: &'a ScanFile<'a, P, O>,
    /// Raw file source bytes (or empty when unreadable/missing).
    pub source_bytes: FileBytes<'a>,
    /// Completeness and recovery classification of the lend.
    pub lend_state: LendState,
    /// Producing language name.
    pub language_name: &'a LanguageName,
}

/// Static per-group projection inputs shared between `contents` and `checks` passes.
pub(crate) struct GroupViewInputs<'a, S>
where
    S: Tables,
{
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
    /// Optional projected per-position words.
    pub position_words: Option<&'a [TextId]>,
    /// Prepared group.
    pub group: &'a PreparedGroup,
    /// Captured static catalog snapshot.
    pub catalog: &'a CatalogSnapshot,
    /// Active field words slice.
    pub field_words: &'a [CellWord],
    /// Whether field words are fixed or per-file.
    pub vocab: FieldVocabulary,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Host tables keyed by [`HostSource`].
    pub hosted: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Language classification of the visited file.
    pub file_language: FileLanguage,
}

/// Reusable scratch slices updated per group during field and position word projection.
pub(crate) struct GroupProjectionBuffers<'a> {
    /// Per-file field word projection buffer.
    pub file_field_words: &'a mut crate::scan::concepts::file_inputs::types::WordSlice,
    /// Per-file token position word projection buffer.
    pub position_words: &'a mut Vec<TextId>,
}

/// Source bytes and projection mode requested for pre-fill position word projection.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WordProjectionRequest<'a> {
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

/// Prepared binding list and projection state returned by the pre-fill contents phase.
#[derive(Debug)]
pub(crate) struct ContentsPhaseState {
    /// Active binding numbers screened in this group.
    pub binding_nums: Vec<BindingNumber>,
    /// Vocabulary and word projection state prepared for the group.
    pub projection: GroupProjectionState,
}
