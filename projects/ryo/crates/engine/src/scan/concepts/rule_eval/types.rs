//! Per-rule evaluation context, lent numbered file bundle, and local emit request types.

use crate::answers::types::RowKeeping;
use crate::file_visit::types::PreparedGroup;
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, ExtentBounds, NamedEntry};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, HostSource, LanguageWalkSnapshot};
use rustc_hash::FxHashSet;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{ByteSlice, Bytes, SourcePath};
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::types::FileCompleteness;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::{
    catalog::types::Relation,
    cells::types::FileId,
    description::types::{LanguageName, RelationName},
    terms::types::Symbol,
};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::RowCount;
use ryo_tree::{tree_read::types::FileColumns, tree_read::types::Presence};
use std::collections::BTreeMap;

/// Lent numbered file and symbol arena passed into rule evaluation.
pub struct LentFile<'a, F> {
    /// Original parser input carrying the visit's validated UTF-8 ranges.
    pub source: ByteSlice<'a>,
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

/// Language walk and fact-provider loan active during one file evaluation.
pub enum LentFileLoan<'a, F> {
    /// File walk and concrete fact source lent for lazy fills and rendering.
    Lent(LentFile<'a, F>),
    /// No language file was lent for this file (unclaimed or unreadable).
    Absent,
}

/// Materialized cut crossing table and row count produced by `NodeEvalServicePort::evaluate_cut_step`.
#[derive(Debug)]
pub struct MaterializedCut<T> {
    /// Materialized store table for the crossing step.
    pub table: T,
    /// Number of rows in `table`.
    pub rows: RowCount,
}

/// Outcome of evaluating one cut crossing step.
#[derive(Debug)]
pub enum CutStep<T> {
    /// Crossing step materialized rows into a store table.
    Materialized(MaterializedCut<T>),
    /// Crossing step proved empty without materialization.
    Empty,
}

/// Borrowed per-rule evaluation context shared between rule evaluation and emit publication.
pub struct NodeEvalContext<'a, S, Table> {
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
    pub hosted: &'a BTreeMap<HostSource, Result<Table, FileRefusal>>,
    /// Host sources declared for the active binding.
    pub binding_hosted: &'a [HostSource],
    /// Language-declared named tables.
    pub named_tables: &'a [NamedEntry<Table>],
    /// Language-declared named table refusals.
    pub named_errors: &'a [NamedEntry<FileRefusal>],
    /// Selected project layout tables.
    pub project_tables: &'a [NamedEntry<Table>],
    /// Whether syntax recovery left the file incomplete.
    pub syntax_rejected: Presence,
    /// Run-wide paths.
    pub paths: &'a [SourcePath<'a>],
    /// Language classification of the visited file.
    pub file_language: FileLanguage,
}

/// Target emit node and row retention policy for a file-local rule emit.
#[derive(Clone, Copy, Debug)]
pub struct LocalEmitTarget<'a> {
    /// Bound emit node, subject, and keys.
    pub emit_desc: &'a BoundEmit,
    /// Row retention policy.
    pub rows: RowKeeping,
}

/// Indexed catalog and named partial relations gathered for incomplete-read traversal.
pub(super) struct PartialSets {
    /// Catalog relations marked partial.
    pub(super) catalog: FxHashSet<Relation>,
    /// Named relations marked partial.
    pub(super) named: FxHashSet<RelationName>,
}

/// Shared catalog, file, and partial-set inputs for [`crate::completeness::types::IncompleteRead`] scanning.
pub(super) struct IncompleteContext<'a> {
    /// Static catalog snapshot.
    pub(super) catalog: &'a CatalogSnapshot,
    /// Currently evaluated file id.
    pub(super) file: FileId,
    /// Whether syntax recovery left the file incomplete.
    pub(super) syntax_rejected: Presence,
    /// Indexed catalog and named partial relations.
    pub(super) sets: &'a PartialSets,
}
