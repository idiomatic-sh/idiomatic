//! Public `ScreenedFile`, `ScreenedRule`, `FileLend`, and internal screening-pass state types.

use crate::scan::concepts::file_inputs::types::LentProvider;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use crate::screen::types::{Completeness, ParseRecovery, Verdict};
use core::fmt;
use rustc_hash::FxHashMap;
use ryo_language::{FactSource, FillCompleteness, NumberedFile, SourcePath, Symbols};
use ryo_operators::{FileBuffers, HostedNumber};
use ryo_relations::FileId;
use ryo_symbols::TextId;
use ryo_table::{CellWord, Tables};
use std::cell::RefCell;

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

/// Language lend passed into [`super::interface::ScreeningPass::pass`].
pub enum FileLend<'l, 'a, F>
where
    F: FactSource + ?Sized,
{
    /// Language's numbered file and symbol arena borrowed inside `TypedReader::visit`.
    Lent {
        /// Lent numbered file (tree, words, dictionaries, notes, concrete `FactSource`).
        file: &'l mut NumberedFile<'a, F>,
        /// Lent per-file symbol arena.
        symbols: &'l mut Symbols,
    },
    /// No language lend (unclaimed file, failed read, or notes-only path).
    NotLent,
}

impl<F> fmt::Debug for FileLend<'_, '_, F>
where
    F: FactSource + ?Sized,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lent { file, .. } => f
                .debug_struct(stringify!(Lent))
                .field(stringify!(file), file)
                .finish_non_exhaustive(),
            Self::NotLent => f.write_str(stringify!(NotLent)),
        }
    }
}

/// Whether the active language uses static fixed field words or per-file field words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldVocabulary {
    /// Field codes are fixed across every file of the language.
    Fixed,
    /// Field codes vary per file and must be interned per visit.
    PerFile,
}

/// Extracted parse recovery, projection completeness, and fill completeness of a [`FileLend`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LendState {
    /// Syntax parse recovery classification.
    pub parse: ParseRecovery,
    /// Projection completeness flags for contents screening.
    pub completeness: Completeness,
    /// Whether every fill of this file is guaranteed complete.
    pub fills_complete: FillCompleteness,
}

/// Optional lazy fill handles wired into `FileInputs` during the post-fill checks pass.
pub(crate) struct LazyScreenHandles<'a, 'f, S, F>
where
    S: Tables,
    F: FactSource + ?Sized,
{
    /// Lent language provider for first-use catalog fills.
    pub provider: LentProvider<'a, 'f, F>,
    /// Mutable group buffers handle for first-use catalog fills.
    pub buffers: &'a RefCell<&'a mut FileBuffers<S>>,
}

/// Static per-group projection inputs shared between `contents` and `checks` passes.
pub(crate) struct GroupViewInputs<'a, S>
where
    S: Tables,
{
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
    /// Host tables by number.
    pub hosted: &'a FxHashMap<HostedNumber, Result<S::Table, FileRefusal>>,
}
