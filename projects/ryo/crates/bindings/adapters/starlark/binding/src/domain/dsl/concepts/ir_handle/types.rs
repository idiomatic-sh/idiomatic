//! Thin Starlark handle wrappers directly backing canonical `ryo::query::select` builders.

use super::super::ir_expr::types::{CondVal, FlowHandle};
use super::super::ir_ids::types::{StarInt, StarText, TickCount};
use ryo::query::select::{
    Cond, CondGroup, CountBound, CountSelector, CrossSelector, EmitValue, FlowOperator, FlowStep,
    GlobScope, Kinds, LanguageScope, MatchKeySide, NodeVar, PropRef, Property, Query, Selector,
    SpanPoint, SyntaxProperty, ValueMod, WrapperStep,
};
use std::sync::Arc;

/// Niche-optimized owned slot backing [`StepHandle`] so iterative `Drop` traverses chains and branches with zero heap allocations.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StepSlot {
    /// Drained empty slot left behind during iterative `Drop`.
    Empty,
    /// Shared immutable [`SelectorStep`] node.
    Node(Arc<SelectorStep>),
}

/// Reference-counted opaque handle to an immutable [`SelectorStep`] node.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StepHandle(pub(crate) StepSlot);

/// Reference-counted opaque handle to an immutable [`StarBranch`] node.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BranchHandle(pub(crate) Arc<StarBranch>);

/// Reference-counted opaque handle to a materialized canonical [`Query`] and its byte footprint.
#[derive(Debug)]
pub(crate) struct QueryHandle {
    /// Materialized canonical query.
    pub(crate) query: Arc<Query>,
    /// Proportional native byte estimate charged against the module budget.
    pub(crate) estimated_bytes: TickCount,
}

/// Owned materialized [`Query`] paired with its pre-checked proportional native byte estimate.
#[derive(Debug)]
pub(crate) struct MaterializedQuery {
    /// Materialized canonical query.
    pub(crate) query: Query,
    /// Proportional native byte estimate charged against the module budget.
    pub(crate) estimated_bytes: TickCount,
}

/// Positional boundary constraint recorded inside a persistent [`SelectorStep`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StarBoundary {
    /// `.is_first()`.
    First,
    /// `.is_last()`.
    Last,
    /// `.is_only()`.
    Only,
}

/// Eagerly validated inline predicate applied onto a canonical [`Selector`] during materialization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AppliedPred {
    /// `text = ...` or `text = not_(...)`.
    Text(ValueMod<StarText>),
    /// `text = [...]`.
    TextIn(Vec<StarText>),
    /// `text = not_([...])`.
    TextNotIn(Vec<StarText>),
    /// `starts_with = ...` or `starts_with = not_(...)`.
    StartsWith(ValueMod<StarText>),
    /// `ends_with = ...` or `ends_with = not_(...)`.
    EndsWith(ValueMod<StarText>),
    /// `matches = ...` or `matches = not_(...)`.
    Matches(ValueMod<StarText>),
    /// `capture = "..."`.
    Capture(StarText),
    /// `tag = "..."` or `tag = [...]`.
    Tag(Vec<StarText>),
    /// `line = N`.
    LineNum(TickCount),
    /// `line_head = True`.
    LineHead,
    /// `op = ...` or `op = not_(...)`.
    Op(ValueMod<StarText>),
    /// `op = [...]`.
    OpIn(Vec<StarText>),
    /// `op = not_([...])`.
    ExcludeOp(Vec<StarText>),
    /// Cross-node inline property join (`prop = other.prop` or `not_`/`gt`/etc.).
    PropIs(Property, ValueMod<PropRef>),
    /// `fact_prop = ...` or `not_(...)`.
    FactText(SyntaxProperty, ValueMod<StarText>),
    /// `fact_prop = [...]`.
    FactIn(SyntaxProperty, Vec<StarText>),
    /// `fact_prop = not_([...])`.
    FactNotIn(SyntaxProperty, Vec<StarText>),
    /// `fact_prop = N` or `gt(N)` / etc.
    FactNum(SyntaxProperty, ValueMod<StarInt>),
    /// Self-node scalar condition with its proportional byte footprint.
    Check(CondVal),
    /// Positive multi-alternative affix disjunction with exact branch count and byte footprint.
    CheckAny {
        /// Compiled disjunction group.
        group: CondGroup,
        /// Exact count of `FactCondition` branches inside `group`.
        conds: TickCount,
        /// Complete backing-vector and literal string byte footprint.
        bytes: TickCount,
    },
}

/// Root origin of a persistent [`SelectorStep`] chain (boxes rare heavy scopes to keep nodes compact).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SelectorSeed {
    /// Unscoped `select.ast(...)` or branch root.
    Ast {
        /// Kind filter.
        kinds: Kinds,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// Unscoped `select.line(...)`.
    Line {
        /// Line containment scope.
        scope: StarLineScope,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// Unscoped `select.contents(...)`.
    Contents {
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// Language-scoped `select.lang(...).ast(...)`.
    LangAst {
        /// Owning language scope.
        lang: Box<LanguageScope>,
        /// Kind filter.
        kinds: Kinds,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// Language-scoped `select.lang(...).line(...)`.
    LangLine {
        /// Owning language scope.
        lang: Box<LanguageScope>,
        /// Line containment scope.
        scope: StarLineScope,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// Language-scoped `select.lang(...).contents(...)`.
    LangContents {
        /// Owning language scope.
        lang: Box<LanguageScope>,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// Direct `select.glob(...)` promoted to a single-file selector.
    Glob(Box<StarGlob>),
    /// `select.glob(...).ast(...)`.
    GlobAst {
        /// Shared file glob scope handle.
        glob: GlobScopeHandle,
        /// Kind filter.
        kinds: Kinds,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// `select.glob(...).line(...)`.
    GlobLine {
        /// Shared file glob scope handle.
        glob: GlobScopeHandle,
        /// Line containment scope.
        scope: StarLineScope,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
    /// `select.glob(...).contents(...)`.
    GlobContents {
        /// Shared file glob scope handle.
        glob: GlobScopeHandle,
        /// Bound root variable.
        var: NodeVar,
        /// Eagerly validated inline predicates.
        preds: Vec<AppliedPred>,
    },
}

/// Persistent O(1) immutable chain node recording selector operations until final materialization.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SelectorStep {
    /// Chain root seed.
    Seed(SelectorSeed),
    /// Linear navigation step.
    Nav {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Navigation axis.
        axis: StarAxis,
        /// Optional keyed sibling join key.
        key: StarStepKey,
        /// Traversal path modifier.
        path: StarPath,
        /// Target kind filter.
        kinds: Kinds,
        /// Bound variable on the stepped node.
        new_var: NodeVar,
        /// Eagerly validated inline predicates on the stepped node.
        preds: Vec<AppliedPred>,
    },
    /// Positional boundary assertion (`.is_first`, `.is_last`, `.is_only`).
    Boundary {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Boundary constraint kind.
        boundary: StarBoundary,
    },
    /// Attached existential branch (`.has(branch)`).
    HasBranch {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Shared branch handle.
        branch: BranchHandle,
    },
    /// Attached absent branch (`.no(branch)`).
    NoBranch {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Shared branch handle.
        branch: BranchHandle,
    },
    /// Attached counted branch (`.count(branch, bound)`).
    CountBranch {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Shared branch handle.
        branch: BranchHandle,
        /// Cardinality bound.
        bound: CountBound,
    },
    /// Attached scalar condition (`.has(cond)`).
    Check {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Scalar condition.
        cond: Box<Cond>,
    },
    /// Attached CFG path predicate (`.has(path_expr)`).
    Flow {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Cursor handle owning the CFG path predicate.
        owner: NodeVar,
        /// Shared CFG path query handle.
        flow: FlowHandle,
    },
    /// `.emit(var)`.
    Emit {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Emitted capture variable.
        var: NodeVar,
    },
    /// `.emit_line()`.
    EmitLine {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Active primary variable.
        var: NodeVar,
    },
    /// `.emit_first()`.
    EmitFirst {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Active primary variable.
        var: NodeVar,
    },
    /// `.keyed(key)` or `keyed(sel, key)`.
    Keyed {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Active primary variable.
        primary: NodeVar,
        /// Deduplication key variable.
        key: NodeVar,
    },
    /// `.span(start, end)`.
    Span {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Active primary variable.
        primary: NodeVar,
        /// Start span bound.
        start: SpanPoint,
        /// End span bound.
        end: SpanPoint,
    },
    /// `.flow_void()`.
    FlowVoid {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Cursor handle constrained to be dead/unreachable.
        var: NodeVar,
    },
    /// `.with_fields(...)`.
    WithFields {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Extra payload columns.
        fields: Vec<StarPayloadField>,
    },
    /// `.suppress(policy)`.
    Suppress {
        /// Preceding step in the chain.
        prev: StepHandle,
        /// Suppression policy.
        policy: Box<StarSuppression>,
    },
}

/// Closed structural or sibling navigation axis for Starlark step and branch building.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StarAxis {
    /// Named AST field (`field(name, ...)`).
    Field(StarText),
    /// Direct child.
    Child,
    /// Proper descendant.
    Contains,
    /// Immediate parent.
    Parent,
    /// Nearest matching ancestor.
    Nearest,
    /// Any matching ancestor.
    Ancestor,
    /// Following sibling.
    After,
    /// Preceding sibling.
    Before,
    /// Immediately preceding sibling or line.
    Prev,
    /// Immediately following sibling or line.
    Next,
    /// Earlier node in prior order.
    Prior,
    /// Leading trivia/token.
    Leading,
    /// Semantic declaration edge.
    Declaration,
    /// Semantic shadowed-binding edge.
    Shadowed,
}

/// Closed traversal path modifier unpacked from `through` or `outside` kwargs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StarPath {
    /// Direct traversal with no wrapper unwrapping or barriers.
    Direct,
    /// Stop traversal at any AST kind in `barriers`.
    Outside(Vec<StarText>),
    /// Unwrap zero or more `(wrapper_kind, field)` wrappers.
    Through {
        /// Wrapper AST kind.
        wrapper_kind: StarText,
        /// Child field unwrapped on each wrapper.
        field: StarText,
    },
    /// Unwrap any of several wrapper steps paired with their owned string byte footprint.
    ThroughAny {
        /// Wrapper unwrapping steps.
        steps: Vec<WrapperStep>,
        /// Proportional native byte footprint of wrapper kind, field, and inline test strings.
        payload_bytes: TickCount,
    },
}

/// Root edge-key specification attached to a [`StarBranch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StarBranchKey {
    /// Automatic or positional O(1) boundary.
    Auto,
    /// Key branch root against the owning cursor node on `Property`.
    SameProp(Property),
    /// Explicitly bound `(owner, sibling, property)` hash key.
    Explicit {
        /// Owner node handle bound outside the edge.
        owner: NodeVar,
        /// Sibling node handle bound on the branch root.
        sibling: NodeVar,
        /// Shared indexable property.
        property: Property,
    },
}

/// Step edge-key specification used while stepping a `Selector`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StarStepKey {
    /// Automatic or positional O(1) boundary.
    Auto,
    /// Hash-keyed equality on a shared property between `owner` and `sibling`.
    SameProp {
        /// Owner node handle.
        owner: NodeVar,
        /// Target sibling handle.
        sibling: NodeVar,
        /// Shared indexable property.
        property: Property,
    },
}

/// Line containment scope unpacked from `select.line(outside = ..., inside = ...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StarLineScope {
    /// Any line in the file.
    Any,
    /// Only lines outside any AST node in `kinds`.
    Outside(Vec<StarText>),
    /// Only lines inside any AST node in `kinds`.
    Inside(Vec<StarText>),
}

/// Three-state file metadata permission filter unpacked from `glob(..., executable = ..., readable = ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StarFlagFilter {
    /// No constraint.
    Any,
    /// Flag must be raised (`True`).
    Required,
    /// Flag must be lowered (`False`).
    Forbidden,
}

/// Suppression scope target unpacked from `suppress_scoped(arg, scope = ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StarSuppressScope {
    /// Suppress on the emitted finding span.
    Finding,
    /// Suppress on a captured `NodeVar` span.
    Binding(NodeVar),
}

/// Author-facing suppression policy unpacked from `suppress_scoped`, `suppress_comments`, or `audit_comments`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StarSuppression {
    /// No suppression policy.
    None,
    /// Scoped attribute suppression (`suppress_scoped`).
    Scoped {
        /// Attribute argument spelling.
        argument: StarText,
        /// Target finding or captured binding scope.
        scope: StarSuppressScope,
    },
    /// Comment-directive suppression (`suppress_comments`).
    Comments {
        /// Rule identifiers recognized by the comment directive.
        rules: Vec<StarText>,
        /// Directive container regex.
        directive: StarText,
        /// Per-entry rule regex.
        entry: StarText,
    },
    /// Comment-directive audit (`audit_comments`).
    AuditComments {
        /// Rule identifiers recognized by the comment directive.
        rules: Vec<StarText>,
        /// Directive container regex.
        directive: StarText,
        /// Per-entry rule regex.
        entry: StarText,
    },
}

/// Control-flow instruction step operator unpacked from `flow_step_op(step_index, operator)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StarFlowStepOp {
    /// Zero-based step index inside `flow_selector(kinds, ...)`.
    pub(crate) step_index: TickCount,
    /// Closed operator matched at `step_index`.
    pub(crate) operator: FlowOperator,
}

/// Budgeted control-flow step selector pairing a canonical [`FlowStep`] with its owned byte footprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StarFlowSelector {
    /// Canonical SDK control-flow instruction selector.
    pub(crate) step: FlowStep,
    /// Proportional owned string and operator byte footprint of `step`.
    pub(crate) payload_bytes: TickCount,
}

/// Evaluation stage tracked alongside a canonical `Selector` or `GlobScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StarStage {
    /// File path glob (`select.glob("*.py")`).
    FileGlob,
    /// Trailing-slash directory glob (`select.glob("pkg/")`).
    DirGlob,
    /// Whole-file byte contents (`select.contents(...)`).
    Contents,
    /// Source-line scan (`select.line(...)`).
    Line,
    /// AST structural or lexical selector (`select.ast(...)`).
    Ast,
}

/// Closed compatibility marker for directory companion checks on `select.glob(".../")`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DirFilterCompat {
    /// No filters incompatible with directory companion checks were set.
    Allowed,
    /// `executable`, `readable`, or `module` filter was set and forbids directory companions.
    Forbidden,
}

/// Positional seal override set via `.first()` or `.last()` on a `Branch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BranchSealKind {
    /// Default existential seal when passed to `.has(...)`.
    Default,
    /// First matching target (`.first()`).
    First,
    /// Last matching target (`.last()`).
    Last,
}

/// Named structured payload field unpacked from `.with_fields(**cols)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StarPayloadField {
    /// Output field name.
    pub(crate) name: StarText,
    /// Canonical `EmitValue` source.
    pub(crate) value: EmitValue,
    /// Proportional native byte footprint of `name` plus embedded expression literals in `value`.
    pub(crate) payload_bytes: TickCount,
}

/// Thin handle pairing a canonical `LanguageScope` with its literal byte footprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StarLang {
    /// Canonical Ryo language scope (`Selector::lang(...)`).
    pub(crate) scope: LanguageScope,
    /// Proportional native byte footprint of the language name string.
    pub(crate) payload_bytes: TickCount,
}

/// Reference-counted opaque handle to a shared canonical [`GlobScope`] for O(1) `StarGlob` cloning.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GlobScopeHandle(pub(crate) Arc<GlobScope>);

/// Immutable root navigation axis and traversal path shared O(1) across cloned [`StarBranch`] handles.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StarBranchMeta {
    /// Root navigation axis from the owning cursor node.
    pub(crate) axis: StarAxis,
    /// Root traversal path modifier (`Direct`, `Through`, `ThroughAny`, `Outside`).
    pub(crate) path: StarPath,
}

/// Reference-counted opaque handle to shared [`StarBranchMeta`] for O(1) `StarBranch` cloning.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BranchMetaHandle(pub(crate) Arc<StarBranchMeta>);

/// Thin handle pairing a shared `GlobScopeHandle` with its Starlark variable handle and budgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StarGlob {
    /// Shared canonical Ryo glob scope cloned O(1) until mutated or materialized.
    pub(crate) scope: GlobScopeHandle,
    /// File glob vs trailing-slash directory glob.
    pub(crate) stage: StarStage,
    /// Whether directory companion `.has`/`.no` filters are permitted.
    pub(crate) dir_compat: DirFilterCompat,
    /// Whether any directory companion `.has`/`.no` file was attached.
    pub(crate) has_companions: DirFilterCompat,
    /// Capture variable bound when finalized into a `Selector`.
    pub(crate) cursor_var: NodeVar,
    /// Total payload fields attached tracked for eager budget rejection.
    pub(crate) field_count: TickCount,
    /// Proportional native byte footprint incurred whenever this glob is materialized.
    pub(crate) payload_bytes: TickCount,
}

/// Compact O(1)-clone handle wrapping a persistent [`SelectorStep`] chain and budget counters.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StarSelector {
    /// Persistent immutable chain materialized into canonical `Selector` once at query/cross boundaries.
    pub(crate) step: StepHandle,
    /// Stage used for eager stage validation and inline predicate dispatch.
    pub(crate) stage: StarStage,
    /// Capture variable bound on the active cursor node.
    pub(crate) cursor_var: NodeVar,
    /// Primary capture variable currently selected for emission.
    pub(crate) primary_var: NodeVar,
    /// Total arena nodes tracked for eager DAG-bomb rejection.
    pub(crate) node_count: TickCount,
    /// Total conditions attached tracked for eager budget rejection.
    pub(crate) cond_count: TickCount,
    /// Total payload fields attached tracked for eager budget rejection.
    pub(crate) field_count: TickCount,
    /// Proportional native byte footprint incurred whenever this selector is materialized.
    pub(crate) payload_bytes: TickCount,
    /// Newly allocated or cloned native bytes incurred by constructing this single step.
    pub(crate) step_bytes: TickCount,
}

/// Thin handle pairing a canonical `Branch` specification with its Starlark cursor.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StarBranch {
    /// Shared immutable root axis and traversal path (O(1) clone).
    pub(crate) meta: BranchMetaHandle,
    /// Optional `.first()` / `.last()` positional seal.
    pub(crate) seal: BranchSealKind,
    /// Automatic, shared-property, or explicit hash-keyed root edge key.
    pub(crate) root_key: StarBranchKey,
    /// Subtree selector owned by this branch.
    pub(crate) target: StarSelector,
    /// Capture variable bound on the branch root node.
    pub(crate) root_var: NodeVar,
}

/// Complete aggregate node, condition, field, and materialized byte footprint for a selector or cross-file handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SelectorFootprint {
    /// Aggregate selector arena nodes.
    pub(crate) nodes: TickCount,
    /// Aggregate clause-level conditions (`StepNode::conds` / `Selector::conditions`).
    pub(crate) conds: TickCount,
    /// Aggregate extra payload fields (`payload_fields`).
    pub(crate) fields: TickCount,
    /// Complete materialized byte footprint (wrapper + node/edge/cond/field arenas + payload).
    pub(crate) bytes: TickCount,
}

/// Intermediate `.reachable(from_ = ..., to = ...)` handle awaiting `.count(pred)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StarReachable {
    /// Underlying edge-producing selector.
    pub(crate) edges: Selector,
    /// Source vertex key.
    pub(crate) from: MatchKeySide,
    /// Destination vertex key.
    pub(crate) to: MatchKeySide,
    /// Cursor handle of the edge selector.
    pub(crate) cursor_var: NodeVar,
    /// Complete node, condition, field, and materialized byte footprint of `edges`.
    pub(crate) footprint: SelectorFootprint,
}

/// Cross-file selector payload wrapping canonical `CountSelector` or `CrossSelector`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StarCross {
    /// Repo-wide grouping cardinality selector (`.count(pred, by = ...)`).
    Count {
        /// Canonical `CountSelector`.
        selector: Box<CountSelector>,
        /// Cursor handle of the source selector.
        cursor_var: NodeVar,
        /// Independent payload-field count owned directly on `CountSelector::payload_fields`.
        cross_field_count: TickCount,
        /// Currently accounted `Vec<EmitField>` backing bytes included in `footprint.bytes`.
        cross_field_backing: TickCount,
        /// Complete node, condition, field, and materialized byte footprint of `selector`.
        footprint: SelectorFootprint,
    },
    /// Cross-file match, anti-match, cycle, or reachable-count selector.
    Cross {
        /// Canonical `CrossSelector`.
        selector: Box<CrossSelector>,
        /// Cursor handle of the left/edge selector.
        cursor_var: NodeVar,
        /// Independent payload-field count owned directly on `CrossSelector::payload_fields`.
        cross_field_count: TickCount,
        /// Currently accounted `Vec<EmitField>` backing bytes included in `footprint.bytes`.
        cross_field_backing: TickCount,
        /// Complete node, condition, field, and materialized byte footprint of `selector`.
        footprint: SelectorFootprint,
    },
}
