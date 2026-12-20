//! Content-screen clause types, bitmaps, deduplicated tables, and per-file state.
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::TreeNeed;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindsPresent, Presence};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Index of a deduplicated shape or word clause in a [`ClauseTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClauseId(pub usize);

/// Owned textual term inside an unbound prerequisite clause.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClauseSpelling(pub Box<str>);

/// One disjunctive clause of unbound terms, at least one of which must occur in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawClause(pub Arc<BTreeSet<ClauseSpelling>>);

/// Ordered, capped list of prerequisite clauses (build 139's `pair_skip::Clauses`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClauseList {
    /// Conjunctive list of disjunctive clauses, sorted by length then lexicographically.
    pub items: Vec<RawClause>,
}

/// Whether a bound word clause came directly from own-tree source text or a declared fact column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WordClauseOrigin {
    /// Derived strictly from own-tree `SourceText` tokens (never affected by identifier normalization).
    #[default]
    SourceText,
    /// Derived from a language-declared `FactColumn` (conservatively bypassed when a file carries
    /// non-ASCII identifier-like tokens that parser normalization could fold into ASCII spellings).
    FactColumn,
}

/// Deduplication key pairing an unbound word clause with its provenance.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WordClauseKey {
    /// Unbound disjunctive clause spellings.
    pub raw: RawClause,
    /// Provenance of the clause (`SourceText` vs `FactColumn`).
    pub origin: WordClauseOrigin,
}

/// Unbound file prerequisites derived once per `(rule, target)` and cached in `ScreenRequirements`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleRequirements {
    /// Whether the rule is unconditionally unsatisfiable in this target language.
    pub unsatisfiable: UnsatisfiableFlag,
    /// Shape clauses (kind and field alternatives).
    pub shape: ClauseList,
    /// Lexical word clauses (identifier alternatives).
    pub words: ClauseList,
    /// Provenance of `words` (`FactColumn` if any clause came from a declared catalog column).
    pub word_origin: WordClauseOrigin,
}

/// Whether a rule's static prerequisites are already unsatisfiable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnsatisfiableFlag {
    /// Prerequisites may still be satisfied by some file.
    #[default]
    Satisfiable,
    /// No file in this target can satisfy the prerequisites.
    Unsatisfiable,
}

/// Result of retrieving or computing cached requirements for one `(rule, target)`.
#[derive(Clone, Debug)]
pub struct CachedRequirementLookup {
    /// Cached unbound prerequisites.
    pub requirements: Arc<RuleRequirements>,
    /// Whether this call inserted a newly computed entry (counted in `requirement_programs`).
    pub inserted: InsertionState,
}

/// Whether a cache lookup performed a fresh insertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertionState {
    /// Newly computed and inserted.
    Inserted,
    /// Reused an already cached entry.
    Reused,
}

/// Pairing of an admitted binding with its cached unbound prerequisites.
#[derive(Clone, Debug)]
pub struct DerivedBindingRequirements {
    /// Admitted binding number.
    pub binding: BindingNumber,
    /// Cached unbound prerequisites for the binding's owning rule.
    pub requirements: Arc<RuleRequirements>,
}

/// Output of deriving and caching unbound prerequisite clauses before atom interning.
#[derive(Clone, Debug)]
pub struct DerivedRequirements {
    /// Per-binding cached requirements ready for shape/word atom interning.
    pub entries: Vec<DerivedBindingRequirements>,
    /// Count of fresh rule-requirement cache insertions performed.
    pub insertions: Count,
}

/// Output of binding all admitted rules' prerequisite clauses for one target.
#[derive(Debug)]
pub struct PreparedClauses {
    /// Shared immutable clause table.
    pub table: ClauseTable,
    /// Additional `TreeNeed`s contributed by bound clauses per binding.
    pub extra_tree_needs: FxHashMap<BindingNumber, Vec<TreeNeed>>,
    /// Count of fresh rule-requirement cache insertions performed.
    pub insertions: Count,
}

/// Whether a binding can retire directly as `Skip` during the contents pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EarlyRetireEligibility {
    /// Uncut binding with no filled, declared, or hosted reads.
    Eligible,
    /// Must defer exclusion until the checks pass after fill.
    Deferred,
}

/// Whether a binding is split across files by a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutStatus {
    /// Runs solely within one file.
    FileLocal,
    /// Split across files or project-only; contents pass never skips it.
    Cut,
}

/// Bound disjunctive shape clause combining kind bitmap and field-code alternatives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundShapeClause {
    /// Deduplicated clause identity.
    pub id: ClauseId,
    /// Pre-packed bitmap of kind codes intersected via `ryo_tree::tree_read::service::intersects`.
    pub kinds: KindsPresent,
    /// Whether `kinds` holds at least one kind bit.
    pub has_kinds: Presence,
    /// Resolved field codes in this disjunction.
    pub fields: Box<[FieldCode]>,
    /// Present when an alternative could not be resolved in the language vocabulary.
    pub has_unknown: Presence,
}

/// Bound disjunctive word clause holding owner-interned `TextId`s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundWordClause {
    /// Deduplicated clause identity.
    pub id: ClauseId,
    /// Owner-interned word identifiers.
    pub words: Box<[TextId]>,
    /// Present when an alternative could not be resolved or classified as a source word.
    pub has_unknown: Presence,
    /// Provenance of this word clause (`SourceText` vs `FactColumn`).
    pub origin: WordClauseOrigin,
}

/// Pairing of a rule ordinal and its admitted binding number for clause preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClauseBinding {
    /// Owning rule ordinal.
    pub rule: RuleOrdinal,
    /// Actual binding number.
    pub binding: BindingNumber,
}

/// Prepared content-screen metadata for one binding.
#[derive(Clone, Debug)]
pub struct BindingClausePlan {
    /// Unconditional negative flag.
    pub unsatisfiable: UnsatisfiableFlag,
    /// Shape clauses that must all hold before testing words.
    pub shape_clauses: Box<[ClauseId]>,
    /// Word clauses tested only when all shape clauses survive.
    pub word_clauses: Box<[ClauseId]>,
    /// Whether this binding can retire directly to `Skip` during contents.
    pub early_retire: EarlyRetireEligibility,
    /// Whether this binding is cut across files.
    pub cut: CutStatus,
    /// Filled relations read by this binding (checked against `read_in_part`).
    pub filled_reads: Box<[Relation]>,
    /// Whether this binding reads declared or hosted relations.
    pub has_late_reads: Presence,
}

/// Deduplicated bound shape clauses indexed by [`ClauseId`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoundShapeClauses(pub Vec<BoundShapeClause>);

impl core::ops::Deref for BoundShapeClauses {
    type Target = Vec<BoundShapeClause>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for BoundShapeClauses {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[BoundShapeClause]> for BoundShapeClauses {
    fn as_ref(&self) -> &[BoundShapeClause] {
        &self.0
    }
}

/// Deduplicated bound word clauses indexed by [`ClauseId`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoundWordClauses(pub Vec<BoundWordClause>);

impl core::ops::Deref for BoundWordClauses {
    type Target = Vec<BoundWordClause>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for BoundWordClauses {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[BoundWordClause]> for BoundWordClauses {
    fn as_ref(&self) -> &[BoundWordClause] {
        &self.0
    }
}

/// Deduplication map from raw shape clause to its interned [`ClauseId`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShapeClauseDedup(pub FxHashMap<RawClause, ClauseId>);

impl core::ops::Deref for ShapeClauseDedup {
    type Target = FxHashMap<RawClause, ClauseId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ShapeClauseDedup {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Deduplication map from raw word clause key to its interned [`ClauseId`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordClauseDedup(pub FxHashMap<WordClauseKey, ClauseId>);

impl core::ops::Deref for WordClauseDedup {
    type Target = FxHashMap<WordClauseKey, ClauseId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for WordClauseDedup {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Shared immutable table of deduplicated clauses and per-binding clause plans.
#[derive(Clone, Debug, Default)]
pub struct ClauseTable {
    /// Deduplicated shape clauses indexed by `ClauseId`.
    pub shape_clauses: BoundShapeClauses,
    /// Deduplicated word clauses indexed by `ClauseId`.
    pub word_clauses: BoundWordClauses,
    /// Binding-specific clause plans keyed by `BindingNumber`.
    pub by_binding: FxHashMap<BindingNumber, BindingClausePlan>,
}

/// Tri-state memoized answer for one clause in the current file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ClauseAnswer {
    /// Not yet evaluated for the current file.
    #[default]
    Unknown,
    /// At least one alternative is present (or completeness could not prove absence).
    Satisfied,
    /// Every alternative is proved absent under complete coverage.
    Missing,
}

/// Whether the current file's present field words have been projected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FieldProjectionState {
    /// Not yet loaded for this file.
    #[default]
    Unloaded,
    /// Loaded into `present_fields`.
    Loaded,
}

/// Monotonic stamp identifying a file pass inside per-worker scratch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileStamp(pub u64);

/// Raw word identity of a field present in the current file's syntax tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FieldWordKey(pub u64);

/// Per-worker mutable clause answers cleared at every file boundary.
#[derive(Debug, Default)]
pub(crate) struct FileClauseState {
    /// Current file stamp.
    pub stamp: FileStamp,
    /// Cached shape clause answers indexed by `ClauseId`.
    pub shape_answers: Vec<ClauseAnswer>,
    /// Cached word clause answers indexed by `ClauseId`.
    pub word_answers: Vec<ClauseAnswer>,
    /// Whether `present_fields` has been populated for the current file.
    pub fields_loaded: FieldProjectionState,
    /// Set of field-word identities present in the current file's tree.
    pub present_fields: FxHashSet<FieldWordKey>,
    /// Bindings proved excluded in `contents` that were deferred to `checks` until after fill.
    pub deferred_excluded: FxHashSet<BindingNumber>,
}
