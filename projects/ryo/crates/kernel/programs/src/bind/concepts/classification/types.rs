//! Intermediate records produced while classifying selected file-phase inputs.

use crate::bind::concepts::binding_merge::types::BindingSlot;
use crate::bind::types::{BoundCrossing, InputSource, TreeNeed};
use crate::load::types::CompactCatalog;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::partition::types::RuleCut;
use ryo_relations::catalog::types::FactForm;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::RowScope;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::description::types::RelationName;

/// Whether a local file step lies on a gate-required path or a deferred tail-only path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindStepReach {
    /// Step is required along the `Gate` chain feeding `emit` or a split crossing.
    Gate,
    /// Step is only reachable through non-gate inputs (such as an `Antijoin`/`Difference` RHS).
    Tail,
}

/// Catalog metadata queried for one base relation during binding classification.
pub(crate) struct CatalogFacts {
    /// Whether rows belong to one file or the whole project.
    pub scope: RowScope,
    /// Tree reading requirements for the relation.
    pub reading: TreeReading,
    /// Native vs filled fact representation.
    pub form: FactForm,
}

/// Candidate filled catalog relation collected before demand extraction from the merged plan.
#[derive(Clone, Copy, Debug)]
pub struct FilledCandidate {
    /// Lowered relation input slot for matching `InputDemand.input`.
    pub input: RelationInput,
    /// Built-in catalog relation.
    pub relation: Relation,
    /// Whether this relation is needed on a gate-required path or only on a deferred tail path.
    pub reach: BindStepReach,
}

/// Optional gate-vs-tail tree-need split allocated only when tail tree needs are non-empty.
#[derive(Debug)]
pub struct TailTreeSplit {
    /// Tree needs on gate-required file paths.
    pub gate_tree: Box<[TreeNeed]>,
    /// Tree needs read only on deferred tail file paths.
    pub tail_tree: Box<[TreeNeed]>,
}

/// Surviving binding awaiting merged `Lower::logical` + `Prepare::prepare`.
#[derive(Debug)]
pub struct PreparedAttempt {
    /// Original load ordinal.
    pub rule: RuleOrdinal,
    /// Actual binding number.
    pub binding: BindingNumber,
    /// Effective cut for the selected slice.
    pub cut: RuleCut,
    /// Emit descriptor from the lowered rule.
    pub emit: PlanEmit,
    /// Filled catalog relations selected during file steps, each tagged with its gate vs tail reach.
    pub filled: Vec<FilledCandidate>,
    /// Language-declared relations selected during file steps.
    pub declared: Vec<RelationName>,
    /// Canonical tree needs of selected file steps.
    pub tree: Box<[TreeNeed]>,
    /// Which tree reads can be deferred to the tail.
    pub tail_tree_split: TreePartition,
    /// Hosted declarations read during selected file steps.
    pub hosted: Vec<HostedNumber>,
    /// Crossing filter keys interned into the lent owner dictionary.
    pub crossings: Box<[BoundCrossing]>,
}

/// Mutable state accumulated across bindings during one `Bind::bind` call.
#[derive(Debug)]
pub(super) struct BindAccum<'a> {
    /// Active compacted catalog plan for the bindings.
    pub merge_plan: MergeSource<'a>,
    /// Classified ordinary inputs indexed by relation input.
    pub inputs: Vec<InputSource>,
    /// Reusable step-reach classification buffer across bindings.
    pub reach_buf: Vec<BindStepReach>,
    /// Reusable DFS work stack for step-reach classification across bindings.
    pub stack_buf: Vec<StepNumber>,
}

/// Ordered slots paired with the dense workers that still require preparation.
#[derive(Debug)]
pub struct ClassifiedBindings<'a> {
    /// Source selected for worker preparation.
    pub merge_plan: MergeSource<'a>,
    /// Classified ordinary inputs indexed by relation.
    pub inputs: Vec<InputSource>,
    /// Original order, including refused workers.
    pub slots: Vec<BindingSlot>,
    /// Metadata for each worker accepted for preparation.
    pub attempts: Vec<PreparedAttempt>,
    /// Workers submitted to the merger in the same order as attempts.
    pub merge_rules: Vec<WorkerRule>,
}

/// Whether one tree capability is required by a binding's file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NeedState {
    /// Not needed by any selected file step.
    Unneeded,
    /// Needed by at least one selected file step.
    Needed,
}

/// Tree capability flags accumulated for a subset of file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TreeFlags {
    /// Whether any base step requires node fields.
    pub(super) fields: NeedState,
    /// Whether any step renders syntax text.
    pub(super) render: NeedState,
    /// Whether any base step requires token or node words.
    pub(super) words: NeedState,
}

/// Accumulator for one binding's file-step classification.
pub(super) struct StepScan {
    /// Filled relation candidates across all selected file steps, tagged with gate vs tail reach.
    pub(super) filled: Vec<FilledCandidate>,
    /// Declared relation names read.
    pub(super) declared: Vec<RelationName>,
    /// Hosted relation numbers read.
    pub(super) hosted: Vec<HostedNumber>,
    /// Tree capability needs across all selected file steps.
    pub(super) all_tree: TreeFlags,
    /// Tree capability needs on gate-required file steps.
    pub(super) gate_tree: TreeFlags,
}

/// Outcome of inspecting a base step before any catalog lookup.
pub(super) enum BaseScanAction {
    /// Base was completely handled (hosted, given, observation, or declared).
    Handled,
    /// Base names a built-in catalog relation requiring catalog facts.
    NeedsCatalog(Relation),
}

/// Catalog chosen for binding workers, when the load has a plan.
#[derive(Clone, Copy, Debug)]
pub enum MergeSource<'a> {
    /// The load did not supply a planned rule.
    Empty,
    /// Source catalog shared by the selected workers.
    Catalog(&'a CompactCatalog),
}

/// Whether the gate and tail read different parts of the tree.
#[derive(Debug)]
pub enum TreePartition {
    /// All tree needs are already covered by the gate.
    GateOnly,
    /// Some inputs are needed only by the tail.
    Split(TailTreeSplit),
}

/// Ordered prepared attempts passed to binding merge.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct PreparedAttempts(pub Vec<PreparedAttempt>);
