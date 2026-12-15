//! Engine relation classification, catalog metadata snapshot, extent bounds, word-translation
//! caching, and named relation read types.
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{ExecutablePermission, FileRead, InputReadFailure};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::FileRelation;
use ryo_operators::{FileBuffers, RelationInput};
use ryo_relations::catalog::types::{
    FactForm, NameRef, NodeExtent, Relation, RowScope, TreeReading,
};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, Count, Half, ReservedWords};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Classification of the five built-in engine filesystem relations without naming enum variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EngineRelationKind {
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
pub(crate) struct CatalogRelationInfo {
    /// Relation ordinal (`catalog.number_of(relation)`).
    pub number: Count,
    /// Relation wire name (`catalog.name(relation)`).
    pub name: NameRef<'static>,
    /// Column names in row order.
    pub column_names: Box<[NameRef<'static>]>,
    /// Column cell kinds in row order.
    pub kinds: &'static [CellKind],
    /// Relation fact form (`NodeTable` or `Filled`).
    pub fact_form: FactForm,
    /// File or project row scope.
    pub scope: RowScope,
    /// Static native tree reading eligibility.
    pub tree_reading: TreeReading,
    /// Effective node extent when macro expansions are included (for `NodeTable` relations).
    pub extent_included: Option<NodeExtent>,
    /// Effective node extent when macro expansions are excluded (for `NodeTable` relations).
    pub extent_excluded: Option<NodeExtent>,
    /// Built-in engine filesystem relation classification, if any.
    pub engine_kind: Option<EngineRelationKind>,
    /// Pre-built table [`Shape`] matching `columns`.
    pub shape: Shape,
}

/// Snapshot of static catalog metadata captured once during `share` from the injected `Catalog`.
#[derive(Clone, Debug)]
pub(crate) struct CatalogSnapshot {
    /// Every catalog relation in declaration order.
    pub all: &'static [Relation],
    /// Per-relation static metadata keyed by [`Relation`].
    pub by_relation: FxHashMap<Relation, CatalogRelationInfo>,
}

/// Static per-language walk metadata captured once during `share` from `WalkEngine`.
#[derive(Clone, Debug, Default)]
pub(crate) struct LanguageWalkSnapshot {
    /// Relations for which `WalkEngine::includes_expansions(rel)` returns `Included`.
    pub expansions_included: FxHashSet<Relation>,
    /// Relations for which `WalkEngine::coverage(rel)` returns `Coverage::Absent(_)`.
    pub absent_coverage: FxHashSet<Relation>,
    /// Catalog relations bound as `InputSource::Project` (supplied via `project_tables`, not walk).
    pub project_supplied: FxHashSet<Relation>,
    /// Catalog relation identity per `RelationInput` for tree-supplied `InputSource::Absent` reads.
    pub input_relations: FxHashMap<RelationInput, Relation>,
}

/// File extent bounds used to validate provider-written `Node`, `Span`, and `File` columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExtentBounds {
    /// Visited file identifier.
    pub home: FileId,
    /// Total elements in the file's syntax tree.
    pub elements: Count,
    /// Total source byte length of the file.
    pub bytes: Count,
}

/// Bundled per-file inputs for synthesizing one engine filesystem relation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EngineFillRequest<'a> {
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

/// Result of synthesizing one built-in engine filesystem relation.
#[derive(Debug)]
pub(crate) struct EngineFillResult<T> {
    /// Synthesized store table handle.
    pub table: T,
    /// Optional partial read recorded for missing files or metadata failures.
    pub partial: Option<PartialRead>,
}

/// Caches base-prefix `Half` translations by frozen-dictionary body identity and extends
/// file-local translations by exclusive `u64` offsets.
#[derive(Clone, Debug, Default)]
pub(crate) struct WordTranslationCache {
    /// Last seen frozen base dictionary for the active file dictionary.
    pub base_snapshot: Option<FrozenDictionary>,
    /// Cached run-word IDs for the frozen base prefix (`0..base.count()`).
    pub base_words: Vec<Half>,
    /// File-local run-word IDs for own words (`base.count()..file_dict.count()`), cleared per file.
    pub own_words: Vec<Half>,
}

/// One relation-keyed entry stored in deterministic insertion order.
#[derive(Debug)]
pub(crate) struct NamedEntry<T> {
    /// Relation name identifying the entry.
    pub relation: RelationName,
    /// Value bound to `relation`.
    pub value: T,
}

/// Separate per-schema results, errors, and partials retained from reading named relations.
#[derive(Debug)]
pub(crate) struct NamedReadResult<T> {
    /// Successfully populated named tables in schema order.
    pub tables: Vec<NamedEntry<T>>,
    /// Per-schema refusals retained independently.
    pub errors: Vec<NamedEntry<FileRefusal>>,
    /// Per-schema partial reads retained independently.
    pub partials: Vec<NamedEntry<PartialRead>>,
}

impl<T> Default for NamedReadResult<T> {
    fn default() -> Self {
        Self {
            tables: Vec::new(),
            errors: Vec::new(),
            partials: Vec::new(),
        }
    }
}

/// Mutable worker handles borrowed during [`super::service::RelationWords::read_named_tables`].
pub(crate) struct NamedReadBuffers<'a, S>
where
    S: Tables,
{
    /// Per-file named relation dictionary written by the language provider.
    pub named_words: &'a mut Dictionary,
    /// Worker run dictionary receiving interned symbols.
    pub run_words: &'a mut Dictionary,
    /// Reserved symbol-to-run translations for this group.
    pub reserved: &'a ReservedWords,
    /// Worker named-word translation cache.
    pub named_cache: &'a mut WordTranslationCache,
    /// Group evaluator buffers.
    pub buffers: &'a mut FileBuffers<S>,
}

/// Read-only parameters for reading language-declared named relations.
pub(crate) struct NamedReadContext<'a> {
    /// Producing language name for provider diagnostics.
    pub language: &'a LanguageName,
    /// Surviving unique named schemas in name order.
    pub schemas: &'a [&'a FileRelation],
    /// File extent bounds for cell validation.
    pub bounds: ExtentBounds,
}

/// Borrowed provider metadata for validating one catalog fill slot.
pub(crate) struct CatalogFillMeta<'a> {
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
pub(crate) struct GroupTableCopy<'a, S>
where
    S: Tables,
{
    /// Read-only store handle decoding source table cells.
    pub reader_store: &'a S,
    /// Source table already filled for the current file.
    pub src_table: &'a S::Table,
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
pub(crate) struct PackedHostTable<P> {
    /// Declared host relation schema.
    pub shape: Shape,
    /// Sendable packed host table block read in place across workers.
    pub packed: P,
}

/// Mutable dictionaries and translation cache borrowed during fill validation.
pub(crate) struct FillWordState<'a> {
    /// Per-file source dictionary written by the provider.
    pub file_dict: &'a Dictionary,
    /// Worker run dictionary receiving interned symbols.
    pub run_dict: &'a mut Dictionary,
    /// Worker word translation cache.
    pub word_cache: &'a mut WordTranslationCache,
}

/// A single host cell before assigning worker-local word IDs.
#[derive(Clone, Copy, Debug)]
pub enum HostValue<'a> {
    /// The supplied value is already a cell word.
    Word(CellWord),
    /// The receiving worker assigns the ordinary ID of this spelling.
    Text(TextBytes<'a>),
}
