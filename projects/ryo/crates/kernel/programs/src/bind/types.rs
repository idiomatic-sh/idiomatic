//! Request, binding, read, crossing, and [`crate::BoundPrograms`] types.

use crate::load::types::{LinkedLanguage, RuleRefusal, SharedLoadedPlan};
use ryo_operators::{Demand, HostedNumber, PlanNodeId, PreparedProgram, RuleOrdinal};
use ryo_plan::{
    lower::types::{BindingNumber, StepNodes, WorkerRule},
    partition::types::RuleCut,
};
use ryo_relations::{catalog::types::Relation, description::types::RelationName};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellWord, Count},
};
use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

/// The owner's selected bindings for one language and compatible load.
#[derive(Clone, Copy, Debug)]
pub struct BindRequest<'a> {
    /// The language whose declared supplies apply.
    pub language: BindLanguage<'a>,
    /// Actual bindings in call order, including aliases and selected slice.
    pub bindings: &'a [WorkerRule],
    /// Interned owner words indexed by actual language kind code.
    pub kind_words: &'a [CellWord],
}

/// Distinguishes files claimed by a linked language from unclaimed files.
#[derive(Clone, Copy, Debug)]
pub enum BindLanguage<'a> {
    /// Files a language claims, with its declarations and supplies.
    Claimed(&'a LinkedLanguage),
    /// Files no language claims.
    Unclaimed,
}

/// Selected file inputs for one successful binding.
#[derive(Clone, Debug)]
pub struct RuleReads {
    /// The relations the language fills, with what is demanded of each.
    pub filled: Box<[FilledRead]>,
    /// The declared relations read by name.
    pub declared: Box<[RelationName]>,
    /// Base and render needs of the actual file steps.
    pub tree: Box<[TreeNeed]>,
    /// The hosted relations read; empty means request-invariant.
    pub hosted: Box<[HostedNumber]>,
}

/// Partition of a binding's file reads into gate-required primary paths vs deferred tail-only paths.
#[derive(Clone, Copy, Debug)]
pub struct GateReads<'a> {
    /// Filled catalog relations on gate-required paths (must be populated before emission is possible).
    pub gate_filled: &'a [FilledRead],
    /// Filled catalog relations read only on non-gate (e.g., `Antijoin`/`Difference` RHS) paths.
    pub tail_filled: &'a [FilledRead],
    /// Tree needs on gate-required paths.
    pub gate_tree: &'a [TreeNeed],
    /// Tree needs read only on non-gate (deferred tail) paths.
    pub tail_tree: &'a [TreeNeed],
}

/// Owned gate-vs-tail read split stored sparsely only for bindings that actually defer tail reads.
#[derive(Clone, Debug)]
pub(crate) struct TailSplit {
    /// Index into `BoundState::bound_rules` (sorted ascending for binary search).
    pub position: Count,
    /// Filled catalog relations on gate-required paths.
    pub gate_filled: Box<[FilledRead]>,
    /// Filled catalog relations read only on deferred tail paths.
    pub tail_filled: Box<[FilledRead]>,
    /// Tree needs on gate-required paths.
    pub gate_tree: Box<[TreeNeed]>,
    /// Tree needs read only on deferred tail paths.
    pub tail_tree: Box<[TreeNeed]>,
}

/// One filled relation a rule reads.
#[derive(Clone, Debug)]
pub struct FilledRead {
    /// The relation.
    pub relation: Relation,
    /// What the rule demands of it.
    pub demand: Demand,
}

/// What a rule needs of the file's tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TreeNeed {
    /// Node fields.
    Fields,
    /// Rendered text.
    Render,
    /// Words.
    Words,
}

/// Where one ordinary unaliased input's rows come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputSource {
    /// Filled by the language.
    Filled(Relation),
    /// A declared relation, by name.
    Named(RelationName),
    /// An ordinary project input identified by relation.
    Project(RelationName),
    /// An ordinary host declaration.
    Hosted(HostedNumber),
    /// None: the input is absent for this language.
    Absent,
}

/// A rule's emit node in the shared merged plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundEmit {
    /// The node in the merged plan.
    pub node: PlanNodeId,
    /// The subject column.
    pub subject: ColumnNumber,
    /// The key columns.
    pub key: Box<[ColumnNumber]>,
}

/// What crosses for a rule, with filter keys interned into the owner dictionary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundCrossing {
    /// Its key filters, interned into the lent dictionary.
    pub keys: Box<[BoundKey]>,
}

/// One key filter with its word interned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundKey {
    /// The column tested.
    pub column: ColumnNumber,
    /// The word in the owner dictionary.
    pub word: TextId,
}

/// Owned data for a successfully prepared binding.
#[derive(Debug)]
pub struct BoundRule {
    /// Output of this binding in the merged graph.
    pub emit: BoundEmit,
    /// Effective cut for the selected binding slice.
    pub cut: RuleCut,
    /// Selected reads used by execution.
    pub reads: RuleReads,
    /// Crossing filters in the owner dictionary.
    pub crossings: Box<[BoundCrossing]>,
}

/// Outcome of one actual binding in attempt order.
#[derive(Debug)]
pub struct BindEntry {
    /// Load ordinal used to group successful bindings.
    pub rule: RuleOrdinal,
    /// Actual binding number used to look up the outcome.
    pub binding: BindingNumber,
    /// Effective binding reads or the retained fault.
    pub result: Result<BoundRule, RuleRefusal>,
}

/// The owner's immutable plan and records for one load and language.
///
/// Only [`crate::bound_programs`] or [`crate::bind::interface::BindServicePort::bind`] can construct `BoundPrograms`.
///
/// ```compile_fail,E0423
/// use ryo_programs::BoundPrograms;
/// fn forged() -> BoundPrograms {
///     BoundPrograms(todo!())
/// }
/// ```
#[derive(Debug)]
pub struct BoundPrograms(BoundState);

/// Deterministic 128-bit content fingerprint identifying one `Programs` load and its compact
/// catalog for safe, pointer-free reuse of its shared `FileSlice` prepared graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SlicePlanFingerprint(pub [u64; 2]);

/// Cached outcome for a load-wide `FileSlice` shared plan lookup.
#[derive(Debug)]
pub(crate) enum SliceCacheOutcome {
    /// Weak handle to the load-wide `FileSlice` plan (expires as soon as all `BoundPrograms` drop).
    Shared(Weak<SharedLoadedPlan>),
    /// Canonical load-wide slice build failed or interned outside the seed; skip repeat attempts.
    Failed,
}

/// Cache entry pairing a load's content fingerprint with its shared `FileSlice` plan outcome.
#[derive(Debug)]
pub(crate) struct WeakSlicePlan {
    /// Deterministic content fingerprint of the load's symbols, relations, operators, and rules.
    pub fingerprint: SlicePlanFingerprint,
    /// Shared weak plan or cached build-failure sentinel.
    pub outcome: SliceCacheOutcome,
}

/// Merged prepared program held by [`BoundState`], either directly or via a load-wide slice plan.
#[derive(Debug)]
pub(crate) enum BoundPlan {
    /// Direct `Arc<PreparedProgram>` (load-shared ordinary plan or standalone fallback build).
    Direct(Arc<PreparedProgram>),
    /// Shared load-wide `FileSlice` plan keeping its remapping metadata alive for sibling groups.
    SharedSlice(Arc<SharedLoadedPlan>),
}

/// Private backing storage for [`BoundPrograms`].
#[derive(Debug)]
pub(crate) struct BoundState {
    /// Merged prepared program shared by workers (reused via `Arc` from load when eligible).
    pub plan: BoundPlan,
    /// Mapping from `(BindingNumber, StepNumber)` to merged `PlanNodeId`.
    pub nodes: StepNodes,
    /// Ordinary unaliased input classifications indexed by `RelationInput`.
    pub inputs: Vec<InputSource>,
    /// Refusals retained by actual binding number.
    pub refusals: BTreeMap<BindingNumber, RuleRefusal>,
    /// Successful bound rules indexed by `bound_index`.
    pub bound_rules: Vec<BoundRule>,
    /// Sparse gate-vs-tail read splits sorted by `position` (empty when no binding defers tail reads).
    pub tail_splits: Vec<TailSplit>,
    /// Actual binding number to position in `bound_rules`.
    pub bound_index: BTreeMap<BindingNumber, Count>,
    /// Load ordinal to successful binding numbers in attempt order.
    pub by_rule: BTreeMap<RuleOrdinal, Box<[BindingNumber]>>,
}

impl From<BoundState> for BoundPrograms {
    fn from(value: BoundState) -> Self {
        Self(value)
    }
}

impl AsRef<BoundState> for BoundPrograms {
    fn as_ref(&self) -> &BoundState {
        &self.0
    }
}
