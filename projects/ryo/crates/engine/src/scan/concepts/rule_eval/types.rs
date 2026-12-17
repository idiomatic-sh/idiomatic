//! Per-rule evaluation context, lent numbered file bundle, and local emit request types.

use crate::file_visit::types::PreparedGroup;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, NamedEntry,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::PartialRead;
use crate::scan::types::RowKeeping;
use crate::scan::types::{FileBytes, FileLanguage, HostSource};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::types::FileCompleteness;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::{cells::types::FileId, description::types::LanguageName, terms::types::Symbol};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::{
    table::types::RowCount, worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::{tree_read::types::FileColumns, tree_read::types::Presence};
use std::collections::BTreeMap;

/// Lent numbered file and symbol arena passed into rule evaluation.
pub struct LentFile<'a, F>
where
    F: FactAccess,
{
    /// Finished file tree written by the walk.
    pub(crate) tree: &'a FileColumns,
    /// Per-element token words (`NO_SYMBOL` for non-leaves or omitted kinds).
    pub(crate) words: &'a [Symbol],
    /// Per-file dictionary for catalog fills and concrete renders.
    pub(crate) fact_words: &'a mut Dictionary,
    /// Independent per-file dictionary for named relation rows.
    pub(crate) named_words: &'a mut Dictionary,
    /// Field names of the language's tree vocabulary.
    pub(crate) fields: &'a FieldNames,
    /// Syntax and lexical completeness of the walk.
    pub(crate) completeness: FileCompleteness,
    /// Per-file notes written when requested.
    pub(crate) notes: &'a Bytes,
    /// Concrete fact source for filling, rendering, and named reads.
    pub(crate) facts: &'a mut F,
    /// Lent per-file symbol arena.
    pub(crate) symbols: &'a mut Symbols,
}

/// Materialized cut crossing table and row count produced by `RuleEvalServicePort::evaluate_cut_step`.
#[derive(Debug)]
pub struct MaterializedCut<T> {
    /// Materialized store table for the crossing step.
    pub(crate) table: T,
    /// Number of rows in `table`.
    pub(crate) rows: RowCount,
}

/// Borrowed per-rule evaluation context shared between rule evaluation and emit publication.
pub struct NodeEvalContext<'a, S>
where
    S: Tables,
{
    /// Visited file identifier.
    pub(crate) file: FileId,
    /// Repository-relative path.
    pub(crate) path: SourcePath<'a>,
    /// Raw file source bytes.
    pub(crate) source_bytes: FileBytes<'a>,
    /// Lent or empty syntax tree.
    pub(crate) tree: &'a FileColumns,
    /// File extent bounds.
    pub(crate) bounds: ExtentBounds,
    /// Producing language name.
    pub(crate) language_name: &'a LanguageName,
    /// Static per-language walk metadata.
    pub(crate) walk: &'a LanguageWalkSnapshot,
    /// Captured static catalog metadata.
    pub(crate) catalog: &'a CatalogSnapshot,
    /// Prepared immutable group.
    pub(crate) group: &'a PreparedGroup,
    /// Lightweight store handle.
    pub(crate) reader_store: &'a S,
    /// Group host tables keyed by [`HostSource`].
    pub(crate) hosted: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Host sources declared for the active binding.
    pub(crate) binding_hosted: &'a [HostSource],
    /// Language-declared named tables.
    pub(crate) named_tables: &'a [NamedEntry<S::Table>],
    /// Language-declared named table refusals.
    pub(crate) named_errors: &'a [NamedEntry<FileRefusal>],
    /// Selected project layout tables.
    pub(crate) project_tables: &'a [NamedEntry<S::Table>],
    /// Whether syntax recovery left the file incomplete.
    pub(crate) syntax_rejected: Presence,
    /// Run-wide paths.
    pub(crate) paths: &'a [SourcePath<'a>],
    /// Language classification of the visited file.
    pub(crate) file_language: FileLanguage,
}

/// Selection and coverage for a file-local emit.
#[derive(Debug)]
pub struct LocalEmitRequest<'a> {
    /// Bound emit node, subject, and keys.
    pub(crate) emit_desc: &'a BoundEmit,
    /// Row retention policy.
    pub(crate) rows: RowKeeping,
    /// Dependent partial reads observed while evaluating this rule.
    pub(crate) partials: Vec<PartialRead>,
}

impl<F: FactAccess> Debug for LentFile<'_, F> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("LentFile")
            .field("words", &self.words.len())
            .finish_non_exhaustive()
    }
}
impl<S: Tables> Debug for NodeEvalContext<'_, S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("NodeEvalContext")
            .field("file", &self.file)
            .field("language", &self.file_language)
            .finish_non_exhaustive()
    }
}
