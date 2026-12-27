//! Internal precompiled Stage-2 expression, predicate, join-step, and subquery IR types.

use crate::direct_match::concepts::vm_ir::search::CompiledTextRegex;
use crate::direct_match::schema::RuleOrdinal;
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use ryo_plan::compare_plan::types::{CompareColumnRef, CompareDistinct, CompareEmitAnchor};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_table::table::types::Count;
use std::sync::Arc;

/// Dense validated relation identifier indexing `CompareProgram::relations`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RelationId(pub(crate) usize);

/// Dense hoisted subquery identifier indexing `CompiledCompareClause::subqueries`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SubqueryId(pub(crate) usize);

/// Dense hoisted cycle-check identifier indexing `CompiledCompareClause::cycles`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CycleId(pub(crate) usize);

/// Precompiled Stage-2 scalar expression (zero regex compilation during execution).
#[derive(Debug)]
pub(crate) enum CompiledCompareExpr {
    /// Read one column from a bound relation row.
    Column(CompareColumnRef),
    /// Constant UTF-8 text literal.
    Text(Arc<str>),
    /// Constant signed 64-bit integer literal.
    Number(i64),
    /// Tuple of compiled scalar expressions.
    Tuple(Vec<Self>),
    /// Concatenate two text expressions.
    Concat(Box<Self>, Box<Self>),
    /// Extract capture group 1 (or group 0 when ungrouped) via precompiled regex.
    Capture(Box<Self>, Arc<CompiledTextRegex>),
    /// Lowercase a text expression.
    Lower(Box<Self>),
    /// Strip an exact prefix.
    StripPrefix(Box<Self>, Arc<str>),
    /// Strip an exact suffix.
    StripSuffix(Box<Self>, Arc<str>),
    /// Unicode character length.
    CharLen(Box<Self>),
    /// Natural sort key encoding embedded ASCII digit runs.
    NaturalKey(Box<Self>),
    /// Checked integer addition.
    Add(Box<Self>, Box<Self>),
    /// Checked integer subtraction.
    Subtract(Box<Self>, Box<Self>),
}

/// Explicit post-order stack frame for iterative `CompiledCompareExpr::clone`.
enum ExprCloneFrame<'a> {
    /// Visit `expr` and push its clone onto `out`.
    Visit(&'a CompiledCompareExpr),
    /// Combine the top `count` cloned items into `CompiledCompareExpr::Tuple`.
    MakeTuple(usize),
    /// Combine the top two cloned items into `CompiledCompareExpr::Concat`.
    MakeConcat,
    /// Wrap the top cloned item in `CompiledCompareExpr::Capture`.
    MakeCapture(Arc<CompiledTextRegex>),
    /// Wrap the top cloned item in `CompiledCompareExpr::Lower`.
    MakeLower,
    /// Wrap the top cloned item in `CompiledCompareExpr::StripPrefix`.
    MakeStripPrefix(Arc<str>),
    /// Wrap the top cloned item in `CompiledCompareExpr::StripSuffix`.
    MakeStripSuffix(Arc<str>),
    /// Wrap the top cloned item in `CompiledCompareExpr::CharLen`.
    MakeCharLen,
    /// Wrap the top cloned item in `CompiledCompareExpr::NaturalKey`.
    MakeNaturalKey,
    /// Combine the top two cloned items into `CompiledCompareExpr::Add`.
    MakeAdd,
    /// Combine the top two cloned items into `CompiledCompareExpr::Subtract`.
    MakeSubtract,
}

/// Iterative post-order stack builder for `CompiledCompareExpr::clone`.
struct ExprCloneBuilder<'a> {
    /// Traversal and reduction work stack.
    work: Vec<ExprCloneFrame<'a>>,
    /// Post-order cloned output stack.
    out: Vec<CompiledCompareExpr>,
}

impl<'a> ExprCloneBuilder<'a> {
    /// Push children of `node` onto `self.work`, or clone leaf nodes directly into `self.out`.
    fn visit(&mut self, node: &'a CompiledCompareExpr) {
        match node {
            CompiledCompareExpr::Column(col) => self.out.push(CompiledCompareExpr::Column(*col)),
            CompiledCompareExpr::Text(text) => {
                self.out.push(CompiledCompareExpr::Text(Arc::clone(text)));
            }
            CompiledCompareExpr::Number(num) => self.out.push(CompiledCompareExpr::Number(*num)),
            CompiledCompareExpr::Tuple(items) => {
                self.work.push(ExprCloneFrame::MakeTuple(items.len()));
                self.work
                    .extend(items.iter().rev().map(ExprCloneFrame::Visit));
            }
            CompiledCompareExpr::Concat(lhs, rhs) => {
                self.work.push(ExprCloneFrame::MakeConcat);
                self.work.push(ExprCloneFrame::Visit(rhs));
                self.work.push(ExprCloneFrame::Visit(lhs));
            }
            CompiledCompareExpr::Capture(inner, regex) => {
                self.work
                    .push(ExprCloneFrame::MakeCapture(Arc::clone(regex)));
                self.work.push(ExprCloneFrame::Visit(inner));
            }
            CompiledCompareExpr::Lower(inner) => {
                self.work.push(ExprCloneFrame::MakeLower);
                self.work.push(ExprCloneFrame::Visit(inner));
            }
            CompiledCompareExpr::StripPrefix(inner, affix) => {
                self.work
                    .push(ExprCloneFrame::MakeStripPrefix(Arc::clone(affix)));
                self.work.push(ExprCloneFrame::Visit(inner));
            }
            CompiledCompareExpr::StripSuffix(inner, affix) => {
                self.work
                    .push(ExprCloneFrame::MakeStripSuffix(Arc::clone(affix)));
                self.work.push(ExprCloneFrame::Visit(inner));
            }
            CompiledCompareExpr::CharLen(inner) => {
                self.work.push(ExprCloneFrame::MakeCharLen);
                self.work.push(ExprCloneFrame::Visit(inner));
            }
            CompiledCompareExpr::NaturalKey(inner) => {
                self.work.push(ExprCloneFrame::MakeNaturalKey);
                self.work.push(ExprCloneFrame::Visit(inner));
            }
            CompiledCompareExpr::Add(lhs, rhs) => {
                self.work.push(ExprCloneFrame::MakeAdd);
                self.work.push(ExprCloneFrame::Visit(rhs));
                self.work.push(ExprCloneFrame::Visit(lhs));
            }
            CompiledCompareExpr::Subtract(lhs, rhs) => {
                self.work.push(ExprCloneFrame::MakeSubtract);
                self.work.push(ExprCloneFrame::Visit(rhs));
                self.work.push(ExprCloneFrame::Visit(lhs));
            }
        }
    }

    /// Reduce one post-order constructor frame on `self.out`.
    fn reduce(&mut self, frame: ExprCloneFrame<'a>) {
        match frame {
            ExprCloneFrame::Visit(node) => self.visit(node),
            ExprCloneFrame::MakeTuple(count) => {
                let base = self.out.len().saturating_sub(count);
                let items = self.out.split_off(base);
                self.out.push(CompiledCompareExpr::Tuple(items));
            }
            ExprCloneFrame::MakeConcat => {
                if let (Some(rhs), Some(lhs)) = (self.out.pop(), self.out.pop()) {
                    self.out
                        .push(CompiledCompareExpr::Concat(Box::new(lhs), Box::new(rhs)));
                }
            }
            ExprCloneFrame::MakeCapture(regex) => {
                if let Some(inner) = self.out.pop() {
                    self.out
                        .push(CompiledCompareExpr::Capture(Box::new(inner), regex));
                }
            }
            ExprCloneFrame::MakeLower => {
                if let Some(inner) = self.out.pop() {
                    self.out.push(CompiledCompareExpr::Lower(Box::new(inner)));
                }
            }
            ExprCloneFrame::MakeStripPrefix(affix) => {
                if let Some(inner) = self.out.pop() {
                    self.out
                        .push(CompiledCompareExpr::StripPrefix(Box::new(inner), affix));
                }
            }
            ExprCloneFrame::MakeStripSuffix(affix) => {
                if let Some(inner) = self.out.pop() {
                    self.out
                        .push(CompiledCompareExpr::StripSuffix(Box::new(inner), affix));
                }
            }
            ExprCloneFrame::MakeCharLen => {
                if let Some(inner) = self.out.pop() {
                    self.out.push(CompiledCompareExpr::CharLen(Box::new(inner)));
                }
            }
            ExprCloneFrame::MakeNaturalKey => {
                if let Some(inner) = self.out.pop() {
                    self.out
                        .push(CompiledCompareExpr::NaturalKey(Box::new(inner)));
                }
            }
            ExprCloneFrame::MakeAdd => {
                if let (Some(rhs), Some(lhs)) = (self.out.pop(), self.out.pop()) {
                    self.out
                        .push(CompiledCompareExpr::Add(Box::new(lhs), Box::new(rhs)));
                }
            }
            ExprCloneFrame::MakeSubtract => {
                if let (Some(rhs), Some(lhs)) = (self.out.pop(), self.out.pop()) {
                    self.out
                        .push(CompiledCompareExpr::Subtract(Box::new(lhs), Box::new(rhs)));
                }
            }
        }
    }
}

impl Clone for CompiledCompareExpr {
    fn clone(&self) -> Self {
        let mut builder = ExprCloneBuilder {
            work: Vec::with_capacity(8_usize),
            out: Vec::with_capacity(8_usize),
        };
        builder.work.push(ExprCloneFrame::Visit(self));
        while let Some(frame) = builder.work.pop() {
            builder.reduce(frame);
        }
        match builder.out.pop() {
            Some(expr) => expr,
            None => Self::Number(0_i64),
        }
    }
}

impl CompiledCompareExpr {
    /// Detach immediate child expressions into `stack`, replacing them with trivial leaves.
    fn detach_children(&mut self, stack: &mut Vec<Self>) {
        match self {
            Self::Column(_) | Self::Text(_) | Self::Number(_) => {}
            Self::Tuple(items) => {
                let taken = std::mem::take(items);
                stack.extend(taken);
            }
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                stack.push(std::mem::replace(lhs.as_mut(), Self::Number(0_i64)));
                stack.push(std::mem::replace(rhs.as_mut(), Self::Number(0_i64)));
            }
            Self::Capture(inner, _)
            | Self::Lower(inner)
            | Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::CharLen(inner)
            | Self::NaturalKey(inner) => {
                stack.push(std::mem::replace(inner.as_mut(), Self::Number(0_i64)));
            }
        }
    }
}

impl Drop for CompiledCompareExpr {
    fn drop(&mut self) {
        let is_trivial = match self {
            Self::Column(_) | Self::Text(_) | Self::Number(_) => true,
            Self::Tuple(items) => items.is_empty(),
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                matches!(
                    lhs.as_ref(),
                    Self::Column(_) | Self::Text(_) | Self::Number(_)
                ) && matches!(
                    rhs.as_ref(),
                    Self::Column(_) | Self::Text(_) | Self::Number(_)
                )
            }
            Self::Capture(inner, _)
            | Self::Lower(inner)
            | Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::CharLen(inner)
            | Self::NaturalKey(inner) => matches!(
                inner.as_ref(),
                Self::Column(_) | Self::Text(_) | Self::Number(_)
            ),
        };
        if is_trivial {
            return;
        }
        let mut stack: Vec<Self> = Vec::with_capacity(8_usize);
        self.detach_children(&mut stack);
        while let Some(mut node) = stack.pop() {
            node.detach_children(&mut stack);
        }
    }
}

/// Pre-indexed right-hand matcher for regex, glob, or membership comparisons.
#[derive(Clone, Debug)]
pub(crate) enum CompiledCompareMatcher {
    /// Direct scalar comparison (`=`, `!=`, `<`, `<=`, `>`, `>=`, `starts_with`, `ends_with`).
    Scalar(CompiledCompareExpr),
    /// Precompiled regex (`matches`, `excludes`, `glob`, `not glob`).
    Regex(Box<CompiledTextRegex>),
    /// Empty glob set that matches zero strings (positive `glob` is false, `not glob` is true).
    NeverMatch,
    /// Pre-indexed exact string set (`in`, `not in`).
    TextSet(Box<FxHashSet<Box<str>>>),
    /// Pre-indexed exact integer set (`in`, `not in`).
    NumberSet(Box<FxHashSet<i64>>),
    /// Pre-indexed length-prefixed string tuple set (`in`, `not in`).
    TupleSet(Box<FxHashSet<Box<[u8]>>>),
}

/// Precompiled scalar comparison.
#[derive(Clone, Debug)]
pub(crate) struct CompiledCompareComparison {
    /// Left operand.
    pub(crate) left: CompiledCompareExpr,
    /// Comparison operator.
    pub(crate) comparison: Comparison,
    /// Right operand or pre-indexed matcher.
    pub(crate) matcher: CompiledCompareMatcher,
}

/// Precompiled boolean predicate tree probing immutable prebuilt indexes (zero per-row index builds).
#[derive(Debug)]
pub(crate) enum CompiledComparePred {
    /// Always true.
    True,
    /// Logical conjunction.
    And(Box<Self>, Box<Self>),
    /// Logical disjunction.
    Or(Box<Self>, Box<Self>),
    /// Precompiled scalar comparison.
    Compare(Arc<CompiledCompareComparison>),
    /// Probe one prebuilt hoisted antijoin, semijoin, or group-count index.
    Subquery(SubqueryId),
    /// Probe one prebuilt hoisted Tarjan SCC cycle check.
    Cycle(CycleId),
}

/// Explicit post-order stack frame for iterative `CompiledComparePred::clone`.
enum PredCloneFrame<'a> {
    /// Visit `pred` and push its clone onto `out`.
    Visit(&'a CompiledComparePred),
    /// Combine the top two cloned predicates into `CompiledComparePred::And`.
    MakeAnd,
    /// Combine the top two cloned predicates into `CompiledComparePred::Or`.
    MakeOr,
}

impl Clone for CompiledComparePred {
    fn clone(&self) -> Self {
        let mut work = Vec::with_capacity(8_usize);
        work.push(PredCloneFrame::Visit(self));
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        while let Some(frame) = work.pop() {
            match frame {
                PredCloneFrame::Visit(node) => match node {
                    Self::True => out.push(Self::True),
                    Self::Compare(comp) => out.push(Self::Compare(Arc::clone(comp))),
                    Self::Subquery(id) => out.push(Self::Subquery(*id)),
                    Self::Cycle(id) => out.push(Self::Cycle(*id)),
                    Self::And(lhs, rhs) => {
                        work.push(PredCloneFrame::MakeAnd);
                        work.push(PredCloneFrame::Visit(rhs));
                        work.push(PredCloneFrame::Visit(lhs));
                    }
                    Self::Or(lhs, rhs) => {
                        work.push(PredCloneFrame::MakeOr);
                        work.push(PredCloneFrame::Visit(rhs));
                        work.push(PredCloneFrame::Visit(lhs));
                    }
                },
                PredCloneFrame::MakeAnd => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::And(Box::new(lhs), Box::new(rhs)));
                    }
                }
                PredCloneFrame::MakeOr => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::Or(Box::new(lhs), Box::new(rhs)));
                    }
                }
            }
        }
        match out.pop() {
            Some(pred) => pred,
            None => Self::True,
        }
    }
}

impl Drop for CompiledComparePred {
    fn drop(&mut self) {
        let is_trivial = match self {
            Self::True | Self::Compare(_) | Self::Subquery(_) | Self::Cycle(_) => true,
            Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                matches!(lhs.as_ref(), Self::True) && matches!(rhs.as_ref(), Self::True)
            }
        };
        if is_trivial {
            return;
        }
        let mut stack: Vec<Self> = Vec::with_capacity(8_usize);
        match self {
            Self::True | Self::Compare(_) | Self::Subquery(_) | Self::Cycle(_) => {}
            Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                stack.push(std::mem::replace(lhs.as_mut(), Self::True));
                stack.push(std::mem::replace(rhs.as_mut(), Self::True));
            }
        }
        while let Some(mut node) = stack.pop() {
            if let Self::And(lhs, rhs) | Self::Or(lhs, rhs) = &mut node {
                stack.push(std::mem::replace(lhs.as_mut(), Self::True));
                stack.push(std::mem::replace(rhs.as_mut(), Self::True));
            }
        }
    }
}

/// One equi-join key pair `(probe_expr, build_expr)` connecting already-joined bindings to a new binding.
#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinKeyPair {
    /// Expression evaluated against already-joined outer bindings.
    pub(crate) probe_expr: CompiledCompareExpr,
    /// Expression evaluated against the newly indexed relation row.
    pub(crate) build_expr: CompiledCompareExpr,
}

/// Execution mode for a hash-indexed join step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinStepMode {
    /// Right binding is referenced downstream; materialize matching pairs.
    InnerJoin,
    /// Right binding is never referenced after this step; deduplicate/semi-join without pair blowup.
    SemiJoin,
}

/// One O(N + M) hash-indexed equi-join step connecting a new binding into the active join tuple.
#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinStep {
    /// Target binding slot index (`0..binding_count`).
    pub(crate) right_binding: Count,
    /// Target validated relation ID.
    pub(crate) right_relation: RelationId,
    /// Inner join vs deduplicated semi-join mode.
    pub(crate) mode: JoinStepMode,
    /// Single-binding filters evaluated while building the hash table.
    pub(crate) right_local_filters: Vec<CompiledComparePred>,
    /// One or more non-constant equi-join key pairs (never empty).
    pub(crate) key_pairs: Vec<CompiledJoinKeyPair>,
    /// Multi-binding residual predicates evaluated eagerly after probing this step.
    pub(crate) post_step_filters: Vec<CompiledComparePred>,
    /// Already-bound slots that become dead immediately after this step and are cleared + deduplicated.
    pub(crate) clear_after: Vec<Count>,
}

/// Polarity of a compiled `not exists` vs `exists` probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExistencePolarity {
    /// Require no matching inner row (`not exists`).
    Absent,
    /// Require at least one matching inner row (`exists`).
    Present,
}

/// Precompiled hash-indexed antijoin (`not exists`) or semijoin (`exists`).
#[derive(Clone, Debug)]
pub(crate) struct CompiledAntijoin {
    /// Polarity (`Absent` for `not exists`, `Present` for `exists`).
    pub(crate) polarity: ExistencePolarity,
    /// Inner validated relation ID.
    pub(crate) relation: RelationId,
    /// Binding index used by the inner row inside `inner_local_filters` / `residual` / `build_expr`.
    pub(crate) inner_binding: Count,
    /// Filters referencing only the inner binding (evaluated once during hash build).
    pub(crate) inner_local_filters: Vec<CompiledComparePred>,
    /// Correlated equi-join keys (empty only when `correlated == Flag::Lowered`).
    pub(crate) key_pairs: Vec<CompiledJoinKeyPair>,
    /// Residual correlated predicates checked only within the matching hash bucket.
    pub(crate) residual: Vec<CompiledComparePred>,
    /// Whether this probe correlates with outer bindings.
    pub(crate) correlated: Flag,
}

/// Precompiled single-pass O(N) hash-bucketed group-count predicate.
#[derive(Clone, Debug)]
pub(crate) struct CompiledGroupCount {
    /// Inner validated relation ID.
    pub(crate) relation: RelationId,
    /// Binding index used by the inner row.
    pub(crate) inner_binding: Count,
    /// Optional distinct column index on the inner relation.
    pub(crate) distinct: CompareDistinct,
    /// Filters referencing only the inner binding (evaluated once during aggregation).
    pub(crate) inner_local_filters: Vec<CompiledComparePred>,
    /// Correlated equi-join keys (empty only when `correlated == Flag::Lowered`).
    pub(crate) key_pairs: Vec<CompiledJoinKeyPair>,
    /// Residual correlated predicates checked only within the matching hash bucket.
    pub(crate) residual: Vec<CompiledComparePred>,
    /// Whether this aggregation correlates with outer bindings.
    pub(crate) correlated: Flag,
    /// Numeric comparison operator against `rhs`.
    pub(crate) comparison: Comparison,
    /// Right-hand numeric expression evaluated against outer bindings.
    pub(crate) rhs: CompiledCompareExpr,
}

/// One hoisted subquery specification built once per clause execution in topological post-order.
#[derive(Clone, Debug)]
pub(crate) enum CompiledSubquery {
    /// Hash-indexed antijoin or semijoin.
    Antijoin(CompiledAntijoin),
    /// Hash-bucketed group-count aggregate.
    GroupCount(CompiledGroupCount),
}

/// Precompiled Tarjan SCC directed-graph cycle check (`cyclic(...)`).
#[derive(Clone, Debug)]
pub(crate) struct CompiledCycleSpec {
    /// Edge relation validated ID.
    pub(crate) edge_relation: RelationId,
    /// Source vertex column index.
    pub(crate) src_column: Count,
    /// Destination vertex column index.
    pub(crate) dst_column: Count,
    /// Starting vertex expression evaluated on outer bindings.
    pub(crate) from_expr: CompiledCompareExpr,
    /// Target vertex expression evaluated on outer bindings.
    pub(crate) to_expr: CompiledCompareExpr,
}

/// One precompiled output field attached to each `CompareHit`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledEmitField {
    /// Output field key.
    pub(crate) name: Box<str>,
    /// Expression computing the emitted cell.
    pub(crate) expr: CompiledCompareExpr,
}

/// One compiled Stage-2 comparison clause inside a `CompareProgram`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledCompareClause {
    /// Zero-based rule ordinal owning this clause.
    pub(crate) rule: RuleOrdinal,
    /// Total number of outer relation bindings (`>= 1`).
    pub(crate) binding_count: Count,
    /// Seed binding index (`0..binding_count`) scanned first (chosen from emit anchor for semi-join optimality).
    pub(crate) seed_binding: Count,
    /// Validated relation ID for `seed_binding`.
    pub(crate) seed_relation: RelationId,
    /// Local filters pushed down to `seed_binding`.
    pub(crate) seed_local_filters: Box<[CompiledComparePred]>,
    /// Ordered hash-indexed equi-join steps joining remaining bindings.
    pub(crate) join_steps: Box<[CompiledJoinStep]>,
    /// All hoisted subqueries (top-level and nested inside `Or`/`And`/filters) in topological post-order.
    pub(crate) subqueries: Box<[CompiledSubquery]>,
    /// All hoisted cycle checks (top-level and nested inside `Or`/`And`/subqueries/filters).
    pub(crate) cycles: Box<[CompiledCycleSpec]>,
    /// Top-level subquery IDs evaluated as conjuncts after joins.
    pub(crate) top_subqueries: Box<[SubqueryId]>,
    /// Top-level cycle IDs evaluated as conjuncts after joins.
    pub(crate) top_cycles: Box<[CycleId]>,
    /// Remaining top-level predicates evaluated after join steps.
    pub(crate) residual_predicates: Box<[CompiledComparePred]>,
    /// Anchor column supplying `(file, span)` for emitted `CompareHit`s.
    pub(crate) anchor: CompareEmitAnchor,
    /// Structured payload fields attached to each `CompareHit`.
    pub(crate) fields: Box<[CompiledEmitField]>,
}
