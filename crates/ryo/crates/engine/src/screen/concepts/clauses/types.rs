//! Content-screen clause types, bitmaps, deduplicated tables, and per-file state.

use super::constants::CLAUSE_CAP;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::RuleOrdinal;
use ryo_plan::BindingNumber;
use ryo_relations::Relation;
use ryo_symbols::TextId;
use ryo_table::Count;
use ryo_tree::{FieldCode, KindsPresent, Presence};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Index of a deduplicated shape or word clause in a [`ClauseTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ClauseId(pub usize);

/// Owned textual term inside an unbound prerequisite clause.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ClauseSpelling(pub Box<str>);

/// One disjunctive clause of unbound terms, at least one of which must occur in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RawClause(pub Arc<BTreeSet<ClauseSpelling>>);

/// Ordered, capped list of prerequisite clauses (build 139's `pair_skip::Clauses`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClauseList {
    /// Conjunctive list of disjunctive clauses, sorted by length then lexicographically.
    pub items: Vec<RawClause>,
}

impl ClauseList {
    /// Constructs a list holding a single disjunctive clause.
    #[must_use = "Use the singleton ClauseList to build rule prerequisites."]
    pub(crate) fn singleton(clause: RawClause) -> Self {
        Self {
            items: vec![clause],
        }
    }

    /// Merges all clauses from `other`, keeping canonical order and capping at [`CLAUSE_CAP`].
    pub(crate) fn include(&mut self, other: &Self) {
        if other.items.is_empty() {
            return;
        }
        self.items.extend(other.items.iter().cloned());
        self.normalize();
    }

    /// Appends one clause and re-normalizes.
    pub(crate) fn push_clause(&mut self, clause: RawClause) {
        self.items.push(clause);
        self.normalize();
    }

    /// Combines two union branches into one disjunctive requirement when both branches are constrained.
    #[must_use = "Use the combined ClauseList for a union step's file prerequisites."]
    pub(crate) fn either(&self, other: &Self) -> Self {
        match (self.items.first(), other.items.first()) {
            (Some(left), Some(right)) if Arc::ptr_eq(&left.0, &right.0) || left == right => {
                Self::singleton(left.clone())
            }
            (Some(left), Some(right)) => {
                let merged: BTreeSet<ClauseSpelling> = left.0.union(&right.0).cloned().collect();
                Self::singleton(RawClause(Arc::new(merged)))
            }
            (None, _) | (_, None) => Self::default(),
        }
    }

    /// Sorts clauses by ascending alternative count, deduplicates, and truncates to [`CLAUSE_CAP`].
    pub(crate) fn normalize(&mut self) {
        self.items.sort_unstable_by(|left, right| {
            left.0
                .len()
                .cmp(&right.0.len())
                .then_with(|| left.cmp(right))
        });
        self.items.dedup();
        self.items.truncate(CLAUSE_CAP);
    }
}

/// Unbound file prerequisites derived once per `(rule, target)` and cached in `ScreenRequirements`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RuleRequirements {
    /// Whether the rule is unconditionally unsatisfiable in this target language.
    pub unsatisfiable: UnsatisfiableFlag,
    /// Shape clauses (kind and field alternatives).
    pub shape: ClauseList,
    /// Lexical word clauses (identifier alternatives).
    pub words: ClauseList,
}

/// Whether a rule's static prerequisites are already unsatisfiable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UnsatisfiableFlag {
    /// Prerequisites may still be satisfied by some file.
    #[default]
    Satisfiable,
    /// No file in this target can satisfy the prerequisites.
    Unsatisfiable,
}

/// Whether a binding can retire directly as `Skip` during the contents pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EarlyRetireEligibility {
    /// Uncut binding with no filled, declared, or hosted reads.
    Eligible,
    /// Must defer exclusion until the checks pass after fill.
    Deferred,
}

/// Whether a binding is split across files by a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutStatus {
    /// Runs solely within one file.
    FileLocal,
    /// Split across files or project-only; contents pass never skips it.
    Cut,
}

/// Bound disjunctive shape clause combining kind bitmap and field-code alternatives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BoundShapeClause {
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
pub(crate) struct BoundWordClause {
    /// Deduplicated clause identity.
    pub id: ClauseId,
    /// Owner-interned word identifiers.
    pub words: Box<[TextId]>,
    /// Present when an alternative could not be resolved or classified as a source word.
    pub has_unknown: Presence,
}

/// Pairing of a rule ordinal and its admitted binding number for clause preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClauseBinding {
    /// Owning rule ordinal.
    pub rule: RuleOrdinal,
    /// Actual binding number.
    pub binding: BindingNumber,
}

/// Prepared content-screen metadata for one binding.
#[derive(Clone, Debug)]
pub(crate) struct BindingClausePlan {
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

/// Shared immutable table of deduplicated clauses and per-binding clause plans.
#[derive(Clone, Debug, Default)]
pub(crate) struct ClauseTable {
    /// Deduplicated shape clauses indexed by `ClauseId`.
    pub shape_clauses: Vec<BoundShapeClause>,
    /// Deduplicated word clauses indexed by `ClauseId`.
    pub word_clauses: Vec<BoundWordClause>,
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

impl FileClauseState {
    /// Clears all per-file clause state and advances the file stamp.
    pub(crate) fn reset_file(&mut self, shape_count: Count, word_count: Count) {
        self.stamp = FileStamp(self.stamp.0.wrapping_add(1_u64));
        self.shape_answers.clear();
        self.shape_answers
            .resize(usize::from(shape_count), ClauseAnswer::Unknown);
        self.word_answers.clear();
        self.word_answers
            .resize(usize::from(word_count), ClauseAnswer::Unknown);
        self.fields_loaded = FieldProjectionState::Unloaded;
        self.present_fields.clear();
        self.deferred_excluded.clear();
    }
}
