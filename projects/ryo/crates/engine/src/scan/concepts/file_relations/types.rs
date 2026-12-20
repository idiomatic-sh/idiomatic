//! Engine relation classification, catalog metadata snapshot, extent bounds, word-translation
//! caching, and named relation read types.
use crate::answers::types::AbsentWord;
use crate::scan::errors::FileRefusal;
use crate::scan::types::HostSource;
use crate::scan::types::PartialRead;
use crate::scan::types::{ExecutablePermission, FileRead, InputReadFailure};

use rustc_hash::FxHashMap;
use ryo_language::connection::types::FileRelation;
use ryo_relations::catalog::types::{
    FactForm, NameRef, NodeExtent, Relation, RowScope, TreeReading,
};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::{CellKind, Count, Half, ReservedWords};
use std::sync::OnceLock;

/// Classification of the five built-in engine filesystem relations without naming enum variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineRelationKind {
    /// One-column `[File]` inventory relation (`filesystem.file`).
    File,
    /// Two-column `[File, Flag]` permission relation (`filesystem.executable`).
    Executable,
    /// Four-column `[File, Number, Span, Symbol]` line relation (`filesystem.line`).
    Line,
    /// Two-column `[File, Number]` line-count relation (`filesystem.line-count`).
    LineCount,
    /// Three-column `[File, Symbol, Span]` read-failure relation (`filesystem.read-failure`).
    ReadFailure,
}

/// Static per-relation metadata captured once during `share` from the injected `Catalog`.
#[derive(Clone, Debug)]
pub struct CatalogRelationInfo {
    /// Relation ordinal (`catalog.number_of(relation)`).
    pub(crate) number: Count,
    /// Relation wire name (`catalog.name(relation)`).
    pub(crate) name: NameRef<'static>,
    /// Column names in row order.
    pub(crate) column_names: Box<[NameRef<'static>]>,
    /// Column cell kinds in row order.
    pub(crate) kinds: &'static [CellKind],
    /// Relation fact form (`NodeTable` or `Filled`).
    pub(crate) fact_form: FactForm,
    /// File or project row scope.
    pub(crate) scope: RowScope,
    /// Static native tree reading eligibility.
    pub(crate) tree_reading: TreeReading,
    /// Effective node extent when macro expansions are included (for `NodeTable` relations).
    pub(crate) extent_included: Option<NodeExtent>,
    /// Effective node extent when macro expansions are excluded (for `NodeTable` relations).
    pub(crate) extent_excluded: Option<NodeExtent>,
    /// Built-in engine filesystem relation classification, if any.
    pub(crate) engine_kind: Option<EngineRelationKind>,
    /// Pre-built table [`Shape`] matching `columns`, initialized lazily on first access.
    pub(crate) shape: OnceLock<Shape>,
}

/// Snapshot of static catalog metadata captured once during `share` from the injected `Catalog`.
#[derive(Clone, Debug)]
pub struct CatalogSnapshot {
    /// Every catalog relation in declaration order.
    pub all: &'static [Relation],
    /// Per-relation static metadata keyed by [`Relation`].
    pub by_relation: FxHashMap<Relation, CatalogRelationInfo>,
}

/// File extent bounds used to validate provider-written `Node`, `Span`, and `File` columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtentBounds {
    /// Visited file identifier.
    pub home: FileId,
    /// Total elements in the file's syntax tree.
    pub elements: Count,
    /// Total source byte length of the file.
    pub bytes: Count,
}

/// Bundled per-file inputs for synthesizing one engine filesystem relation.
#[derive(Clone, Copy, Debug)]
pub struct EngineFillRequest<'a> {
    /// Classified engine relation kind.
    pub kind: EngineRelationKind,
    /// Catalog relation identity.
    pub relation: Relation,
    /// Visited file identifier.
    pub file_id: FileId,
    /// Pure in-memory file read outcome.
    pub read: FileRead<'a>,
    /// Independent executable-permission result.
    pub executable: Result<ExecutablePermission, &'a InputReadFailure>,
}

/// Completeness of one synthesized built-in engine relation.
#[derive(Debug)]
pub enum EngineFillPartial {
    /// No partial read recorded during synthesis.
    Whole,
    /// File was missing, unreadable, or had permission metadata errors.
    Partial(PartialRead),
}

/// Result of synthesizing one built-in engine filesystem relation.
#[derive(Debug)]
pub struct EngineFillResult<T> {
    /// Synthesized store table handle.
    pub table: T,
    /// Completeness recorded for missing files or metadata failures.
    pub partial: EngineFillPartial,
}

/// Caches base-prefix `Half` translations by frozen-dictionary body identity and extends
/// file-local translations by exclusive `u64` offsets.
#[derive(Clone, Debug, Default)]
pub struct WordTranslationCache {
    /// Last seen frozen base dictionary for the active file dictionary.
    pub(super) base_snapshot: Option<FrozenDictionary>,
    /// Cached run-word IDs for the frozen base prefix (`0..base.count()`).
    pub(super) base_words: Vec<Half>,
    /// File-local run-word IDs for own words (`base.count()..file_dict.count()`), cleared per file.
    pub(super) own_words: Vec<Half>,
}

/// One relation-keyed entry stored in deterministic insertion order.
#[derive(Debug)]
pub struct NamedEntry<T> {
    /// Relation name identifying the entry.
    pub relation: RelationName,
    /// Value bound to `relation`.
    pub value: T,
}

/// Separate per-schema results, errors, and partials retained from reading named relations.
#[derive(Debug)]
pub struct NamedReadResult<T> {
    /// Successfully populated named tables in schema order.
    pub tables: Vec<NamedEntry<T>>,
    /// Per-schema refusals retained independently.
    pub errors: Vec<NamedEntry<FileRefusal>>,
    /// Per-schema partial reads retained independently.
    pub partials: Vec<NamedEntry<PartialRead>>,
}

/// Mutable worker handles borrowed during [`super::interface::NamedReadServicePort::read_named_tables`].
#[derive(Debug)]
pub struct NamedReadBuffers<'a> {
    /// Per-file named relation dictionary written by the language provider.
    pub named_words: &'a mut Dictionary,
    /// Worker run dictionary receiving interned symbols.
    pub run_words: &'a mut Dictionary,
    /// Reserved symbol-to-run translations for this group.
    pub reserved: &'a ReservedWords,
    /// Worker named-word translation cache.
    pub named_cache: &'a mut WordTranslationCache,
}

/// Read-only parameters for reading language-declared named relations.
#[derive(Debug)]
pub struct NamedReadContext<'a> {
    /// Producing language name for provider diagnostics.
    pub language: &'a LanguageName,
    /// Surviving unique named schemas in name order.
    pub schemas: &'a [&'a FileRelation],
    /// File extent bounds for cell validation.
    pub bounds: ExtentBounds,
}

/// Borrowed provider metadata for validating one catalog fill slot.
#[derive(Debug)]
pub struct CatalogFillMeta<'a> {
    /// Producing language name for provider diagnostics.
    pub language: &'a LanguageName,
    /// Catalog relation being validated.
    pub relation: Relation,
    /// Valid file extent bounds.
    pub bounds: ExtentBounds,
    /// Reserved symbol-to-run translations for this language.
    pub reserved: &'a ReservedWords,
}

/// Borrowed source table, schema, and dictionary metadata for copying a filled table across groups.
#[derive(Debug)]
pub struct GroupTableCopy<'a, T> {
    /// Source table already filled for the current file.
    pub src_table: &'a T,
    /// Table schema describing column cell kinds.
    pub shape: &'a Shape,
    /// Source group's run dictionary decoding `CellKind::Symbol` cells.
    pub src_dict: &'a Dictionary,
    /// Source group's reserved absent word identity.
    pub src_absent: AbsentWord,
    /// Destination group's reserved absent word identity.
    pub dst_absent: AbsentWord,
}

/// Materialized host table shape and sendable packed block returned by `fill_shared_host_tables`.
#[derive(Debug)]
pub struct PackedHostTable<P> {
    /// Declared host relation schema.
    pub shape: Shape,
    /// Sendable packed host table block read in place across workers.
    pub packed: P,
}

/// Packed shared host tables (or per-source refusals) keyed by [`HostSource`].
#[repr(transparent)]
#[derive(Debug)]
pub struct SharedHostTableMap<P>(
    pub std::collections::BTreeMap<HostSource, Result<PackedHostTable<P>, FileRefusal>>,
);

impl<P> Default for SharedHostTableMap<P> {
    fn default() -> Self {
        Self(std::collections::BTreeMap::new())
    }
}

impl<P> core::ops::Deref for SharedHostTableMap<P> {
    type Target = std::collections::BTreeMap<HostSource, Result<PackedHostTable<P>, FileRefusal>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<P> core::ops::DerefMut for SharedHostTableMap<P> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<P> IntoIterator for SharedHostTableMap<P> {
    type Item = (HostSource, Result<PackedHostTable<P>, FileRefusal>);
    type IntoIter =
        std::collections::btree_map::IntoIter<HostSource, Result<PackedHostTable<P>, FileRefusal>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, P> IntoIterator for &'a SharedHostTableMap<P> {
    type Item = (&'a HostSource, &'a Result<PackedHostTable<P>, FileRefusal>);
    type IntoIter =
        std::collections::btree_map::Iter<'a, HostSource, Result<PackedHostTable<P>, FileRefusal>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Per-job materialized host tables (or per-source refusals) keyed by [`HostSource`].
#[cfg(test)]
#[repr(transparent)]
#[derive(Debug)]
pub struct JobHostTableMap<T>(pub std::collections::BTreeMap<HostSource, Result<T, FileRefusal>>);

#[cfg(test)]
impl<T> Default for JobHostTableMap<T> {
    fn default() -> Self {
        Self(std::collections::BTreeMap::new())
    }
}

#[cfg(test)]
impl<T> core::ops::Deref for JobHostTableMap<T> {
    type Target = std::collections::BTreeMap<HostSource, Result<T, FileRefusal>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[cfg(test)]
impl<T> core::ops::DerefMut for JobHostTableMap<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[cfg(test)]
impl<T> IntoIterator for JobHostTableMap<T> {
    type Item = (HostSource, Result<T, FileRefusal>);
    type IntoIter = std::collections::btree_map::IntoIter<HostSource, Result<T, FileRefusal>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Mutable dictionaries and translation cache borrowed during fill validation.
#[derive(Debug)]
pub struct FillWordState<'a> {
    /// Per-file source dictionary written by the provider.
    pub file_dict: &'a Dictionary,
    /// Worker run dictionary receiving interned symbols.
    pub run_dict: &'a mut Dictionary,
    /// Worker word translation cache.
    pub word_cache: &'a mut WordTranslationCache,
}

/// A validated language table needs a map into its worker vocabulary.
#[derive(Debug, Clone, Copy)]
pub(super) enum FileDictionaryPoint {
    /// Construct the map for one table.
    Snapshot,
}

/// Encoded line payload accompanying the file identifier.
pub(super) struct LineCells {
    /// One-based source line number.
    pub number: CellWord,
    /// Encoded byte interval.
    pub span: CellWord,
    /// Interned line contents.
    pub symbol: CellWord,
}
