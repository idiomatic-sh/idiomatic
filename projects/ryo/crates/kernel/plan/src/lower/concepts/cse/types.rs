//! Types for cross-rule multi-query CSE (scan widening plans and reuse modes).

use crate::lower::concepts::projection_bases::types::OwnedInput;
use crate::lower::concepts::projection_bases::types::ResolvedWorkerBase;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

/// Cost-isolation bitmask keeping expensive native columns (such as `Elements.text`) in separate widening groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct CostBucket(pub u8);

/// Index into the `rules` slice passed to `build_logical_plan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RuleIndex(pub usize);

/// Index into [`WidenPlan::groups`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WidenGroupIndex(pub usize);

/// Composite key identifying one step within one worker rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RuleStepKey {
    /// Index into the worker `rules` slice.
    pub rule: RuleIndex,
    /// Step number inside that rule's `PlannedRule.steps`.
    pub step: StepNumber,
}

/// One projected `(output_name, source_column)` pair in authored projection order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ProjectedPair {
    /// Output column name emitted by the `Select`.
    pub output: ColumnName,
    /// Underlying column name read from the base relation.
    pub source: ColumnName,
}

/// Ordered projection signature distinguishing two scans over the same filtered base.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ProjectionSignature(pub Vec<ProjectedPair>);

/// Native tree form and physical column ordinal resolved for one logical base column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TreeColumnInfo {
    /// Native tree traversal form.
    pub form: TreeForm,
    /// Physical column ordinal in that tree form.
    pub physical: ColumnNumber,
}

/// Precomputed per-rule consumer adjacency and resolved base metadata for `super::service::build_widen_plan`.
#[derive(Debug, Default)]
pub struct WidenedRuleMeta {
    /// For each step index, the downstream consumer steps that read it.
    pub consumers: Vec<Vec<StepNumber>>,
    /// Resolved base input and schema for each `OperatorCall::Base` step.
    pub bases: FxHashMap<StepNumber, ResolvedWorkerBase>,
}

/// Grouping key identifying a family of single-source filtered base scans eligible for widening.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct WidenGroupKey {
    /// Resolved base relation input (`OwnedInput::Tree` or `OwnedInput::Catalog`).
    pub base: OwnedInput,
    /// Alpha-normalized (`$0`) and predicate-canonicalized filter condition.
    pub condition: PlanExpression,
    /// Native column cost-isolation bucket (keeps expensive columns like `Elements.text` isolated).
    pub cost_bucket: CostBucket,
}

/// How one rule's eligible base scan consumes its group's widened scan node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidenReuse {
    /// Reuse the widened scan `PlanNodeId` directly without a wrapper projection.
    Direct,
    /// Emit a lightweight `Select(widened, orig_items, Every)` projection over the widened scan.
    Project,
}

/// One candidate base scan step discovered during pre-merge analysis.
#[derive(Clone, Debug)]
pub(super) struct WidenCandidate {
    /// Rule index in the `rules` slice passed to `build_logical_plan`.
    pub rule_index: RuleIndex,
    /// Local step number of the `Select` inside that rule's `PlannedRule.steps`.
    pub step_index: StepNumber,
    /// Local step index of the `Base` source step.
    pub base_step: StepNumber,
    /// Whether direct reuse (zero wrapper) is sound for this rule step.
    pub reuse: WidenReuse,
    /// Projected source column names in authored item order.
    pub projected_sources: Vec<ColumnName>,
    /// Ordered `(output, source)` projection signature.
    pub signature: ProjectionSignature,
}

/// Synthesized widened scan recipe shared across all rules in one group.
#[derive(Clone, Debug)]
pub struct WidenedGroupPlan {
    /// Widened `Select` operator call projecting the union of source columns under canonical names.
    pub widened_call: OperatorCall,
}

/// Per-(rule, step) lookup action applied during `merge_worker_rule`.
#[derive(Clone, Copy, Debug)]
pub struct WidenStepAction {
    /// Index into [`WidenPlan::groups`].
    pub group_index: WidenGroupIndex,
    /// Local step index of the `Base` source step.
    pub base_step: StepNumber,
    /// Whether this rule step reuses the widened scan directly or projects from it.
    pub reuse: WidenReuse,
}

/// How one rule's eligible two-source base join consumes its group's widened join node.
#[derive(Clone, Debug)]
pub enum PairWidenReuse {
    /// Reuse the widened join `PlanNodeId` directly without a wrapper projection.
    Direct,
    /// Emit a lightweight `Select(widened, wrapper_items, Every)` projection over the widened join.
    Project(Box<OperatorCall>),
}

/// Per-(rule, step) lookup action applied to a two-source widened join during `merge_worker_rule`.
#[derive(Clone, Debug)]
pub struct PairWidenStepAction {
    /// Index into [`WidenPlan::pair_groups`].
    pub group_index: WidenGroupIndex,
    /// Local step index of the left `Base` source step.
    pub left_base_step: StepNumber,
    /// Local step index of the right `Base` source step.
    pub right_base_step: StepNumber,
    /// Whether this rule step reuses the widened join directly or projects from it.
    pub reuse: PairWidenReuse,
}

/// Precomputed cross-rule projection-widening plan for one `build_logical_plan` call.
#[derive(Debug, Default)]
pub struct WidenPlan {
    /// Active widened scan groups (only groups with at least two distinct projections).
    pub groups: Vec<WidenedGroupPlan>,
    /// Lookup from `(rule_index, step_index)` to its widening action.
    pub actions: FxHashMap<RuleStepKey, WidenStepAction>,
    /// Active widened two-source base join groups.
    pub pair_groups: Vec<WidenedGroupPlan>,
    /// Lookup from `(rule_index, step_index)` to its two-source join widening action.
    pub pair_actions: FxHashMap<RuleStepKey, PairWidenStepAction>,
}

/// Accumulated candidate scans sharing one [`WidenGroupKey`].
pub(super) struct GroupBucket {
    /// Grouping key.
    pub key: WidenGroupKey,
    /// Schema of the underlying base relation.
    pub base_shape: Shape,
    /// Distinct authored projection signatures observed in this group.
    pub distinct_projections: FxHashSet<ProjectionSignature>,
    /// Union of source column names requested across all candidates.
    pub union_set: FxHashSet<ColumnName>,
    /// All candidate steps assigned to this group.
    pub candidates: Vec<WidenCandidate>,
}

/// Resolved candidate paired with its final per-signature [`WidenReuse`] mode.
pub(super) struct ResolvedCandidate {
    /// Original candidate metadata.
    pub candidate: WidenCandidate,
    /// Final reuse decision (`Direct` or `Project`).
    pub reuse: WidenReuse,
}

/// Extracted distinct base column names and authored projection signature for one `Select`.
pub(super) struct ExtractedProjection {
    /// Projected source column names in authored order.
    pub sources: Vec<ColumnName>,
    /// Authored `(output, source)` projection signature.
    pub signature: ProjectionSignature,
}
