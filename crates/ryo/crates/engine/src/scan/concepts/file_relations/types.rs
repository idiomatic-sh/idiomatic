//! Engine relation classification, catalog metadata snapshot, extent bounds, word-translation
//! caching, and named relation read types.

use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{ExecutablePermission, FileRead, InputReadFailure};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{FileProject, FileRelation, WalkRequest};
use ryo_relations::{
    FactForm, FileId, LanguageName, NameRef, NodeExtent, Relation, RelationName, RowScope,
    TreeReading,
};
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, Count, Half, ReservedWords, Shape};
use ryo_tree::FileTree;
use std::collections::BTreeMap;

/// Classification of the four built-in engine filesystem relations without naming enum variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EngineRelationKind {
    /// One-column `[File]` inventory relation (`filesystem.file`).
    File,
    /// Two-column `[File, Flag]` permission relation (`filesystem.executable`).
    Executable,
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
    /// Own-tree node relation (`syntax-tree`), discovered via metadata without naming variants.
    pub syntax_tree: Option<Relation>,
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

/// Separate per-schema results, errors, and partials retained from reading named relations.
#[derive(Debug)]
pub(crate) struct NamedReadResult<T> {
    /// Successfully populated named tables keyed by relation name string in deterministic order.
    pub tables: BTreeMap<String, T>,
    /// Per-schema refusals retained independently.
    pub errors: FxHashMap<RelationName, FileRefusal>,
    /// Per-schema partial reads retained independently.
    pub partials: FxHashMap<RelationName, PartialRead>,
}

impl<T> Default for NamedReadResult<T> {
    fn default() -> Self {
        Self {
            tables: BTreeMap::new(),
            errors: FxHashMap::default(),
            partials: FxHashMap::default(),
        }
    }
}

/// Read-only parameters for reading language-declared named relations.
pub(crate) struct NamedReadContext<'a> {
    /// Producing language name for provider diagnostics.
    pub language: &'a LanguageName,
    /// Surviving unique named schemas in name order.
    pub schemas: &'a [&'a FileRelation],
    /// Finished file syntax tree.
    pub tree: &'a FileTree,
    /// Original walk request for this file.
    pub walk: WalkRequest<'a>,
    /// Read-only project observation view.
    // ignore: idiomatic.arch/no-dyn-trait - carries public ScanFile::observe field mandated by engine/api.txt
    pub observe: &'a dyn FileProject,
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

/// Mutable dictionaries and translation cache borrowed during fill validation.
pub(crate) struct FillWordState<'a> {
    /// Per-file source dictionary written by the provider.
    pub file_dict: &'a ryo_symbols::Dictionary,
    /// Worker run dictionary receiving interned symbols.
    pub run_dict: &'a mut ryo_symbols::Dictionary,
    /// Worker word translation cache.
    pub word_cache: &'a mut WordTranslationCache,
}
