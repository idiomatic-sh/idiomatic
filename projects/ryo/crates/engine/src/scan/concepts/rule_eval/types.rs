//! Per-rule evaluation context, lent numbered file bundle, and local emit request types.

use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, NamedEntry,
};
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, HostSource};
use ryo_language::{Bytes, FieldNames, FileCompleteness, SourcePath, Symbols};
use ryo_programs::BoundEmit;
use ryo_relations::{cells::types::FileId, description::types::LanguageName, terms::types::Symbol};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::{
    table::types::RowCount, worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::{tree_read::types::FileColumns, tree_read::types::Presence};
use std::collections::BTreeMap;

/// Lent numbered file and symbol arena passed into rule evaluation.
pub(crate) struct LentFile<'a, F>
where
    F: FactAccess,
{
    /// Finished file tree written by the walk.
    pub tree: &'a FileColumns,
    /// Per-element token words (`NO_SYMBOL` for non-leaves or omitted kinds).
    pub words: &'a [Symbol],
    /// Per-file dictionary for catalog fills and concrete renders.
    pub fact_words: &'a mut Dictionary,
    /// Independent per-file dictionary for named relation rows.
    pub named_words: &'a mut Dictionary,
    /// Field names of the language's tree vocabulary.
    pub fields: &'a FieldNames,
    /// Syntax and lexical completeness of the walk.
    pub completeness: FileCompleteness,
    /// Per-file notes written when requested.
    pub notes: &'a Bytes,
    /// Concrete fact source for filling, rendering, and named reads.
    pub facts: &'a mut F,
    /// Lent per-file symbol arena.
    pub symbols: &'a mut Symbols,
}

/// Materialized cut crossing table and row count produced by `NodeExecutionServicePort::evaluate_cut_step`.
pub(crate) struct MaterializedCut<T> {
    /// Materialized store table for the crossing step.
    pub table: T,
    /// Number of rows in `table`.
    pub rows: RowCount,
}

/// Borrowed per-rule evaluation context shared between rule evaluation and emit publication.
pub(crate) struct NodeEvalContext<'a, S>
where
    S: Tables,
{
    /// Visited file identifier.
    pub file: FileId,
    /// Repository-relative path.
    pub path: SourcePath<'a>,
    /// Raw file source bytes.
    pub source_bytes: FileBytes<'a>,
    /// Lent or empty syntax tree.
    pub tree: &'a FileColumns,
    /// File extent bounds.
    pub bounds: ExtentBounds,
    /// Producing language name.
    pub language_name: &'a LanguageName,
    /// Static per-language walk metadata.
    pub walk: &'a LanguageWalkSnapshot,
    /// Captured static catalog metadata.
    pub catalog: &'a CatalogSnapshot,
    /// Prepared immutable group.
    pub group: &'a PreparedGroup,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Group host tables keyed by [`HostSource`].
    pub hosted: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Host sources declared for the active binding.
    pub binding_hosted: &'a [HostSource],
    /// Language-declared named tables.
    pub named_tables: &'a [NamedEntry<S::Table>],
    /// Language-declared named table refusals.
    pub named_errors: &'a [NamedEntry<FileRefusal>],
    /// Selected project layout tables.
    pub project_tables: &'a [NamedEntry<S::Table>],
    /// Whether syntax recovery left the file incomplete.
    pub syntax_rejected: Presence,
    /// Run-wide paths.
    pub paths: &'a [SourcePath<'a>],
    /// Language classification of the visited file.
    pub file_language: FileLanguage,
}

/// Selection and coverage for a file-local emit.
pub(crate) struct LocalEmitRequest<'a> {
    /// Bound emit node, subject, and keys.
    pub emit_desc: &'a BoundEmit,
    /// Row retention policy.
    pub rows: RowKeeping,
    /// Dependent partial reads observed while evaluating this rule.
    pub partials: Vec<PartialRead>,
}

/// Location column ordinal and cell kind inspected during row placement.
#[derive(Clone, Copy)]
pub(super) struct LocationColumnSpec {
    /// Column kind (`Span` or `Node`).
    pub(super) kind: CellKind,
    /// Physical column ordinal in the emit table.
    pub(super) column: ColumnNumber,
}
