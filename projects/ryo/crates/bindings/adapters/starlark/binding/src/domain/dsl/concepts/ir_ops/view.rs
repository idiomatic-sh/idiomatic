//! Pure borrowed views for core IR builders, fault formatting, budget checks, and call-input projections.

use super::super::super::constants;
use super::super::super::errors::{DslError, DslFaultMessage};
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{
    ArgIdx, ArgLookup, ArgNode, CallInput, PatternScalar, RyoData, SimpleUnaryScalar, VarLookup,
};
use super::super::ir_expr::types::{ExprOrigin, ExprVal, ModifierOp, ModifierPayload, SeriesVal};
use super::super::ir_handle::types::{
    DirFilterCompat, SelectorFootprint, SelectorSeed, SelectorStep, StarAxis, StarBranch,
    StarCross, StarGlob, StarLineScope, StarPath, StarStage, StarSuppressScope, StarSuppression,
    StepSlot,
};
use super::super::ir_ids::types::{ArenaDepth, ArgIndex, StarAttr, TickCount};
use super::super::value_text::constants as val_const;
use super::types::{BinaryExprOp, BinarySeriesOp, LowerLimitKind, SeriesAggOp};
use ryo::query::select::{
    Cond, CountSelector, CrossSelector, EmitValue, Expr, GlobScope, Kinds, MatchKeySide, NodeVar,
    PropRef, Property, Query, Selector, ValueMod, WindowSeries,
};

/// Pure borrowed view formatting a `DslError::Fault` from a context/message `StarAttr`.
#[derive(Clone, Copy)]
pub(crate) struct FaultView<'a>(pub(crate) StarAttr<'a>);

impl FaultView<'_> {
    /// Construct a `DslError::Fault` carrying `self.0`.
    pub(crate) fn into_error(self) -> DslError {
        DslError::Fault(DslFaultMessage(Box::from(self.0.0)))
    }

    /// Construct a `DslError::Fault` combining `self.0` and `detail` with `val_const::CTX_SEP`.
    pub(crate) fn with_detail(self, detail: StarAttr<'_>) -> DslError {
        let mut message = String::with_capacity(
            self.0
                .0
                .len()
                .saturating_add(val_const::CTX_SEP.len())
                .saturating_add(detail.0.len()),
        );
        message.push_str(self.0.0);
        message.push_str(val_const::CTX_SEP);
        message.push_str(detail.0);
        DslError::Fault(DslFaultMessage(message.into_boxed_str()))
    }
}

/// Pure borrowed view projecting comparator modifiers into Ryo SDK modifiers and conditions.
#[derive(Clone, Copy)]
pub(crate) struct ModifierView(pub(crate) ModifierOp);

impl ModifierView {
    /// Wrap `value` in a `ValueMod` matching `self.0`.
    pub(crate) const fn wrap<T>(self, value: T) -> ValueMod<T> {
        match self.0 {
            ModifierOp::Not => ValueMod::Not(value),
            ModifierOp::Gt => ValueMod::Gt(value),
            ModifierOp::Ge => ValueMod::Ge(value),
            ModifierOp::Lt => ValueMod::Lt(value),
            ModifierOp::Le => ValueMod::Le(value),
        }
    }

    /// Build a fluent [`Cond`] comparing `lhs` and `rhs` using `self.0`.
    pub(crate) fn compare_expr(self, lhs: Expr, rhs: Expr) -> Cond {
        match self.0 {
            ModifierOp::Not => lhs.ne(rhs),
            ModifierOp::Gt => lhs.gt(rhs),
            ModifierOp::Ge => lhs.ge(rhs),
            ModifierOp::Lt => lhs.lt(rhs),
            ModifierOp::Le => lhs.le(rhs),
        }
    }
}

/// Pure borrowed view applying [`StarSuppression`] fluently onto any Ryo SDK builder.
#[derive(Clone, Copy)]
pub(crate) struct SuppressionView<'a>(pub(crate) &'a StarSuppression);

impl SuppressionView<'_> {
    /// Estimate proportional owned string bytes inside `self.0`.
    pub(crate) fn payload_bytes(self) -> TickCount {
        let bytes = match self.0 {
            StarSuppression::None => 0_usize,
            StarSuppression::Scoped { argument, .. } => argument.0.len().saturating_add(64_usize),
            StarSuppression::Comments {
                rules,
                directive,
                entry,
            }
            | StarSuppression::AuditComments {
                rules,
                directive,
                entry,
            } => rules.iter().fold(
                directive
                    .0
                    .len()
                    .saturating_add(entry.0.len())
                    .saturating_add(64_usize),
                |acc, rule| acc.saturating_add(rule.0.len()).saturating_add(24_usize),
            ),
        };
        TickCount(bytes)
    }

    /// Apply `self.0` onto a [`Selector`].
    pub(crate) fn apply_selector(self, selector: Selector) -> Selector {
        match self.0 {
            StarSuppression::None => selector,
            StarSuppression::Scoped { argument, scope } => match *scope {
                StarSuppressScope::Finding => selector.suppress_scoped(argument.as_ref()),
                StarSuppressScope::Binding(var) => {
                    selector.suppress_scoped_on(argument.as_ref(), var)
                }
            },
            StarSuppression::Comments {
                rules,
                directive,
                entry,
            } => selector.suppress_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
            StarSuppression::AuditComments {
                rules,
                directive,
                entry,
            } => selector.suppress_audit_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
        }
    }

    /// Apply `self.0` onto a [`GlobScope`].
    pub(crate) fn apply_glob(self, scope: GlobScope) -> GlobScope {
        match self.0 {
            StarSuppression::None => scope,
            StarSuppression::Scoped {
                argument,
                scope: target,
            } => match *target {
                StarSuppressScope::Finding => scope.suppress_scoped(argument.as_ref()),
                StarSuppressScope::Binding(var) => scope.suppress_scoped_on(argument.as_ref(), var),
            },
            StarSuppression::Comments {
                rules,
                directive,
                entry,
            } => scope.suppress_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
            StarSuppression::AuditComments {
                rules,
                directive,
                entry,
            } => scope.suppress_audit_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
        }
    }

    /// Apply `self.0` onto a [`CountSelector`].
    pub(crate) fn apply_count(self, count: CountSelector) -> CountSelector {
        match self.0 {
            StarSuppression::None => count,
            StarSuppression::Scoped { argument, scope } => match *scope {
                StarSuppressScope::Finding => count.suppress_scoped(argument.as_ref()),
                StarSuppressScope::Binding(var) => count.suppress_scoped_on(argument.as_ref(), var),
            },
            StarSuppression::Comments {
                rules,
                directive,
                entry,
            } => count.suppress_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
            StarSuppression::AuditComments {
                rules,
                directive,
                entry,
            } => count.suppress_audit_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
        }
    }

    /// Apply `self.0` onto a [`CrossSelector`].
    pub(crate) fn apply_cross(self, cross: CrossSelector) -> CrossSelector {
        match self.0 {
            StarSuppression::None => cross,
            StarSuppression::Scoped { argument, scope } => match *scope {
                StarSuppressScope::Finding => cross.suppress_scoped(argument.as_ref()),
                StarSuppressScope::Binding(var) => cross.suppress_scoped_on(argument.as_ref(), var),
            },
            StarSuppression::Comments {
                rules,
                directive,
                entry,
            } => cross.suppress_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
            StarSuppression::AuditComments {
                rules,
                directive,
                entry,
            } => cross.suppress_audit_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
        }
    }

    /// Apply `self.0` onto a [`Query`].
    pub(crate) fn apply_query(self, query: Query) -> Query {
        match self.0 {
            StarSuppression::None => query,
            StarSuppression::Scoped { argument, scope } => match *scope {
                StarSuppressScope::Finding => query.suppress_scoped(argument.as_ref()),
                StarSuppressScope::Binding(var) => query.suppress_scoped_on(argument.as_ref(), var),
            },
            StarSuppression::Comments {
                rules,
                directive,
                entry,
            } => query.suppress_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
            StarSuppression::AuditComments {
                rules,
                directive,
                entry,
            } => query.suppress_audit_comments(
                rules.iter().map(AsRef::as_ref),
                directive.as_ref(),
                entry.as_ref(),
            ),
        }
    }
}

/// Pure borrowed view constructing bare property-read `ExprVal`s from a `NodeVar`.
#[derive(Clone, Copy)]
pub(crate) struct NodeVarView(pub(crate) NodeVar);

impl NodeVarView {
    /// Construct a bare property-read `ExprVal` for `self.0.<prop>`.
    pub(crate) fn read_expr(self, prop: Property) -> ExprVal {
        ExprVal {
            expr: Expr::prop(self.0, prop),
            origin: ExprOrigin::BareRead(PropRef::of(self.0, prop)),
            nodes: TickCount(1_usize),
            depth: ArenaDepth(0_usize),
            payload_bytes: TickCount(64_usize),
        }
    }
}

/// Pure borrowed view validating expression/selector node and nesting budgets.
#[derive(Clone, Copy)]
pub(crate) struct BudgetView(pub(crate) TickCount);

impl BudgetView {
    /// Verify adding `added` stays within the exact cap for `kind` (`Nodes`, `Conds`, or `Fields`).
    pub(crate) fn add_within_limit(
        self,
        added: TickCount,
        kind: LowerLimitKind,
    ) -> Result<TickCount, DslError> {
        let cap = match kind {
            LowerLimitKind::Nodes => constants::MAX_LOWER_NODES,
            LowerLimitKind::Conds => constants::MAX_LOWER_CONDS,
            LowerLimitKind::Fields => constants::MAX_LOWER_FIELDS,
        };
        let next = self.0.0.saturating_add(added.0);
        if next > cap {
            return Err(FaultView(StarAttr(constants::ERR_LOWER_NODES)).into_error());
        }
        Ok(TickCount(next))
    }

    /// Verify `self.0` and `depth` stay within `MAX_LOWER_NODES` and `MAX_LOWER_DEPTH`.
    pub(crate) fn check_with_depth(self, depth: ArenaDepth) -> Result<(), DslError> {
        if depth.0 > constants::MAX_LOWER_DEPTH {
            return Err(FaultView(StarAttr(constants::ERR_LOWER_DEPTH)).into_error());
        }
        if self.0.0 > constants::MAX_LOWER_NODES {
            return Err(FaultView(StarAttr(constants::ERR_LOWER_NODES)).into_error());
        }
        Ok(())
    }
}

/// Pure borrowed view validating line-anchor branch axis compatibility.
#[derive(Clone, Copy)]
pub(crate) struct StageBranchView(pub(crate) StarStage);

impl StageBranchView {
    /// Reject non-prev/next branch axes and non-wildcard AST kinds on `StarStage::Line`.
    pub(crate) fn check_branch_axis(self, branch: &StarBranch) -> Result<(), DslError> {
        if self.0 != StarStage::Line {
            return Ok(());
        }
        if !matches!(branch.meta.as_ref().axis, StarAxis::Prev | StarAxis::Next) {
            return Err(FaultView(StarAttr(constants::ERR_LINE_BRANCH_AXIS)).into_error());
        }
        let mut cursor = &branch.target.step.0;
        while let StepSlot::Node(step) = cursor {
            match step.as_ref() {
                SelectorStep::Seed(SelectorSeed::Ast { kinds, .. }) => {
                    if *kinds != Kinds::wildcard() {
                        return Err(FaultView(StarAttr(val_const::ERR_LINE_NAV_KIND)).into_error());
                    }
                    break;
                }
                SelectorStep::Seed(_) => break,
                SelectorStep::Nav {
                    prev,
                    axis,
                    kinds,
                    path,
                    ..
                } => {
                    if !matches!(axis, StarAxis::Prev | StarAxis::Next) {
                        return Err(FaultView(StarAttr(val_const::ERR_LINE_NAV_AXIS)).into_error());
                    }
                    if !matches!(path, StarPath::Direct) {
                        return Err(FaultView(StarAttr(val_const::ERR_LINE_NAV_PATH)).into_error());
                    }
                    if *kinds != Kinds::wildcard() {
                        return Err(FaultView(StarAttr(val_const::ERR_LINE_NAV_KIND)).into_error());
                    }
                    cursor = &prev.0;
                }
                SelectorStep::Boundary { prev, .. }
                | SelectorStep::HasBranch { prev, .. }
                | SelectorStep::NoBranch { prev, .. }
                | SelectorStep::CountBranch { prev, .. }
                | SelectorStep::Check { prev, .. }
                | SelectorStep::Flow { prev, .. }
                | SelectorStep::Emit { prev, .. }
                | SelectorStep::EmitLine { prev, .. }
                | SelectorStep::EmitFirst { prev, .. }
                | SelectorStep::Keyed { prev, .. }
                | SelectorStep::Span { prev, .. }
                | SelectorStep::FlowVoid { prev, .. }
                | SelectorStep::WithFields { prev, .. }
                | SelectorStep::Suppress { prev, .. } => {
                    cursor = &prev.0;
                }
            }
        }
        Ok(())
    }
}

/// Pure borrowed view estimating the native byte footprint of a [`ModifierPayload`].
#[derive(Clone, Copy)]
pub(crate) struct ModifierPayloadView<'a>(pub(crate) &'a ModifierPayload);

impl ModifierPayloadView<'_> {
    /// Estimate the owned native byte footprint of `self.0`.
    pub(crate) fn payload_bytes(self) -> TickCount {
        let bytes = match self.0 {
            ModifierPayload::Text(text) => text.0.len().saturating_add(64_usize),
            ModifierPayload::TextList(items) => items.iter().fold(64_usize, |acc, item| {
                acc.saturating_add(item.0.len()).saturating_add(24_usize)
            }),
            ModifierPayload::TupleSet(rows) => rows.iter().fold(64_usize, |acc, row| {
                row.iter().fold(
                    acc.saturating_add(size_of::<Vec<Box<str>>>()),
                    |sum, cell| sum.saturating_add(cell.0.len()).saturating_add(24_usize),
                )
            }),
            ModifierPayload::Number(_) => 64_usize,
            ModifierPayload::Expr(expr) => expr
                .payload_bytes
                .0
                .max(expr.nodes.0.saturating_mul(64_usize)),
        };
        TickCount(bytes)
    }
}

/// Pure `Copy` view combining owned `Vec<ExprVal>` items by value into an `Expr::tuple`.
#[derive(Clone, Copy)]
pub(crate) struct TupleExprView(pub(crate) DslByteBudget);

impl TupleExprView {
    /// Build a budgeted `Expr::tuple` moving `items` by value without redundant `Expr` cloning.
    pub(crate) fn build_tuple(self, items: Vec<ExprVal>) -> Result<ExprVal, DslError> {
        let total_nodes = items
            .iter()
            .fold(1_usize, |acc, item| acc.saturating_add(item.nodes.0));
        let max_depth = items
            .iter()
            .fold(0_usize, |acc, item| acc.max(item.depth.0));
        let total_bytes = items.iter().fold(64_usize, |acc, item| {
            acc.saturating_add(item.payload_bytes.0)
        });
        if total_bytes > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let nodes = TickCount(total_nodes);
        let depth = ArenaDepth(max_depth.saturating_add(1_usize));
        BudgetView(nodes).check_with_depth(depth)?;
        let exprs = items.into_iter().map(|item| item.expr);
        Ok(ExprVal {
            expr: Expr::tuple(exprs),
            origin: ExprOrigin::Compound,
            nodes,
            depth,
            payload_bytes: TickCount(total_bytes),
        })
    }
}

impl StarLineScope {
    /// Return the owned native byte footprint of `Inside` / `Outside` kind strings.
    pub(crate) fn payload_bytes(&self) -> TickCount {
        let bytes = match self {
            Self::Any => 0_usize,
            Self::Outside(kinds) | Self::Inside(kinds) => {
                kinds.iter().fold(0_usize, |acc, item| {
                    acc.saturating_add(item.0.len()).saturating_add(24_usize)
                })
            }
        };
        TickCount(bytes)
    }
}

impl StarPath {
    /// Return the exact owned string byte footprint carried by this traversal path modifier.
    pub(crate) fn payload_bytes(&self) -> TickCount {
        let bytes = match self {
            Self::Direct => 0_usize,
            Self::Outside(barriers) => barriers.iter().fold(0_usize, |acc, item| {
                acc.saturating_add(item.0.len()).saturating_add(24_usize)
            }),
            Self::Through {
                wrapper_kind,
                field,
            } => wrapper_kind
                .0
                .len()
                .saturating_add(field.0.len())
                .saturating_add(64_usize),
            Self::ThroughAny { payload_bytes, .. } => payload_bytes.0,
        };
        TickCount(bytes)
    }
}

impl<'a> CallInput<'a> {
    /// Look up an `ArgNode` by index inside `self`, failing loudly on out-of-bounds.
    pub(crate) fn node(&self, idx: ArgIdx) -> Result<&ArgNode<'a>, DslError> {
        match self.nodes.get(idx.0) {
            Some(node) => Ok(node),
            None => Err(FaultView(StarAttr(val_const::ERR_INVALID_ARG_IDX)).into_error()),
        }
    }

    /// Look up positional argument `pos` inside `self`.
    pub(crate) fn pos_at(&self, pos: ArgIndex) -> ArgLookup {
        match self.pos.get(pos.0) {
            Some(&idx) => ArgLookup::Present(idx),
            None => ArgLookup::Absent,
        }
    }

    /// Look up named keyword argument `name` inside `self`.
    pub(crate) fn named_at(&self, name: StarAttr<'_>) -> ArgLookup {
        match self
            .named
            .iter()
            .find(|entry| entry.name.as_ref() == name.0)
        {
            Some(entry) => ArgLookup::Present(entry.value),
            None => ArgLookup::Absent,
        }
    }
}

impl StarCross {
    /// Return the cursor `NodeVar` of `self`.
    pub(crate) const fn cursor_var(&self) -> NodeVar {
        match self {
            Self::Count { cursor_var, .. } | Self::Cross { cursor_var, .. } => *cursor_var,
        }
    }

    /// Return the complete materialized [`SelectorFootprint`] of `self`.
    pub(crate) const fn footprint(&self) -> SelectorFootprint {
        match self {
            Self::Count { footprint, .. } | Self::Cross { footprint, .. } => *footprint,
        }
    }
}

impl StarGlob {
    /// Finalize `self` into a canonical `Selector`, binding its cursor unless it is a directory companion.
    pub(crate) fn materialize_selector(&self) -> Selector {
        let sel = self.scope.as_ref().clone().into_selector();
        if self.has_companions == DirFilterCompat::Forbidden {
            sel
        } else {
            sel.bind(self.cursor_var)
        }
    }
}

/// Pure `Copy` view applying budgeted consuming transforms and projections onto owned [`ExprVal`] and [`SeriesVal`].
#[derive(Clone, Copy)]
pub(crate) struct ExprOpsView(pub(crate) DslByteBudget);

impl ExprOpsView {
    /// Consume `val` into a canonical `MatchKeySide` (`Prop` for bare reads, `Expr` otherwise) within `self.0`.
    pub(crate) fn into_match_key_side(self, val: ExprVal) -> Result<MatchKeySide, DslError> {
        if val.payload_bytes.0 > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(match val.origin {
            ExprOrigin::BareRead(prop_ref) => MatchKeySide::prop(prop_ref),
            ExprOrigin::Flow(_) | ExprOrigin::Compound => MatchKeySide::expr(val.expr),
        })
    }

    /// Consume `val` into a canonical `EmitValue` (`Prop` for bare reads, `Expr` otherwise) within `self.0`.
    pub(crate) fn into_payload_value(self, val: ExprVal) -> Result<EmitValue, DslError> {
        if val.payload_bytes.0 > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(match val.origin {
            ExprOrigin::BareRead(prop_ref) => EmitValue::prop(prop_ref),
            ExprOrigin::Flow(_) | ExprOrigin::Compound => EmitValue::expr(val.expr),
        })
    }
    /// Wrap owned `val` in a simple unary [`Expr`] operator without re-cloning, enforcing budgets.
    pub(crate) fn apply_simple_unary(
        self,
        val: ExprVal,
        op: SimpleUnaryScalar,
    ) -> Result<ExprVal, DslError> {
        let nodes = TickCount(val.nodes.0.saturating_add(1_usize));
        let depth = ArenaDepth(val.depth.0.saturating_add(1_usize));
        let payload_bytes = val.payload_bytes.0.saturating_add(64_usize);
        if payload_bytes > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        BudgetView(nodes).check_with_depth(depth)?;
        let expr = match op {
            SimpleUnaryScalar::CharLen => val.expr.char_len(),
            SimpleUnaryScalar::Lower => val.expr.lower(),
            SimpleUnaryScalar::NaturalKey => val.expr.natural_key(),
            SimpleUnaryScalar::FirstInFile => val.expr.first_in_file(),
            SimpleUnaryScalar::PrevInFile => val.expr.prev_in_file(),
            SimpleUnaryScalar::PriorCountInFile => val.expr.prior_count_in_file(),
            SimpleUnaryScalar::CountInFile => val.expr.count_in_file(),
        };
        Ok(ExprVal {
            expr,
            origin: ExprOrigin::Compound,
            nodes,
            depth,
            payload_bytes: TickCount(payload_bytes),
        })
    }

    /// Wrap owned `val` in a text/pattern unary [`Expr`] operator without re-cloning, enforcing budgets.
    pub(crate) fn apply_pattern_unary(
        self,
        val: ExprVal,
        op: PatternScalar,
        lit: StarAttr<'_>,
    ) -> Result<ExprVal, DslError> {
        let nodes = TickCount(val.nodes.0.saturating_add(1_usize));
        let depth = ArenaDepth(val.depth.0.saturating_add(1_usize));
        let payload_bytes = val
            .payload_bytes
            .0
            .saturating_add(lit.0.len())
            .saturating_add(64_usize);
        if payload_bytes > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        BudgetView(nodes).check_with_depth(depth)?;
        let expr = match op {
            PatternScalar::CountMatches => val.expr.count_matches(lit.0),
            PatternScalar::DistinctMatches => val.expr.distinct_matches(lit.0),
            PatternScalar::StripPrefix => val.expr.strip_prefix(lit.0),
            PatternScalar::StripSuffix => val.expr.strip_suffix(lit.0),
        };
        Ok(ExprVal {
            expr,
            origin: ExprOrigin::Compound,
            nodes,
            depth,
            payload_bytes: TickCount(payload_bytes),
        })
    }

    /// Combine owned `lhs` and `rhs` with a binary [`Expr`] operator without re-cloning, enforcing budgets.
    pub(crate) fn combine_binary(
        self,
        lhs: ExprVal,
        rhs: ExprVal,
        op: BinaryExprOp,
    ) -> Result<ExprVal, DslError> {
        let nodes = TickCount(
            lhs.nodes
                .0
                .saturating_add(rhs.nodes.0)
                .saturating_add(1_usize),
        );
        let depth = ArenaDepth(lhs.depth.0.max(rhs.depth.0).saturating_add(1_usize));
        let payload_bytes = lhs
            .payload_bytes
            .0
            .saturating_add(rhs.payload_bytes.0)
            .saturating_add(64_usize);
        if payload_bytes > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        BudgetView(nodes).check_with_depth(depth)?;
        let expr = match op {
            BinaryExprOp::Concat => lhs.expr.concat(rhs.expr),
            BinaryExprOp::Add => lhs.expr.add(rhs.expr),
            BinaryExprOp::Subtract => lhs.expr.subtract(rhs.expr),
        };
        Ok(ExprVal {
            expr,
            origin: ExprOrigin::Compound,
            nodes,
            depth,
            payload_bytes: TickCount(payload_bytes),
        })
    }

    /// Consume `val` into `WindowSeries::value` without re-cloning, enforcing budgets.
    pub(crate) fn lift_series_value(self, val: ExprVal) -> Result<SeriesVal, DslError> {
        let nodes = TickCount(val.nodes.0.saturating_add(1_usize));
        let depth = ArenaDepth(val.depth.0.saturating_add(1_usize));
        let payload_bytes = val.payload_bytes.0.saturating_add(64_usize);
        if payload_bytes > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        BudgetView(nodes).check_with_depth(depth)?;
        Ok(SeriesVal {
            series: WindowSeries::value(val.expr),
            nodes,
            depth,
            payload_bytes: TickCount(payload_bytes),
        })
    }

    /// Combine owned `lhs` and `rhs` with a binary [`WindowSeries`] operator without re-cloning, enforcing budgets.
    pub(crate) fn combine_series(
        self,
        lhs: SeriesVal,
        rhs: SeriesVal,
        op: BinarySeriesOp,
    ) -> Result<SeriesVal, DslError> {
        let nodes = TickCount(
            lhs.nodes
                .0
                .saturating_add(rhs.nodes.0)
                .saturating_add(1_usize),
        );
        let depth = ArenaDepth(lhs.depth.0.max(rhs.depth.0).saturating_add(1_usize));
        let payload_bytes = lhs
            .payload_bytes
            .0
            .saturating_add(rhs.payload_bytes.0)
            .saturating_add(64_usize);
        if payload_bytes > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        BudgetView(nodes).check_with_depth(depth)?;
        let series = match op {
            BinarySeriesOp::Difference => lhs.series.difference(rhs.series),
            BinarySeriesOp::PriorMax => lhs.series.prior_max(rhs.series),
        };
        Ok(SeriesVal {
            series,
            nodes,
            depth,
            payload_bytes: TickCount(payload_bytes),
        })
    }

    /// Consume `series` into an aggregate [`Expr`] (`maximum` or `distinct_count`) without re-cloning.
    pub(crate) fn aggregate_series(
        self,
        series: SeriesVal,
        op: SeriesAggOp,
    ) -> Result<ExprVal, DslError> {
        let nodes = TickCount(series.nodes.0.saturating_add(1_usize));
        let depth = ArenaDepth(series.depth.0.saturating_add(1_usize));
        let payload_bytes = series.payload_bytes.0.saturating_add(64_usize);
        if payload_bytes > self.0.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        BudgetView(nodes).check_with_depth(depth)?;
        let expr = match op {
            SeriesAggOp::Maximum => Expr::maximum(series.series),
            SeriesAggOp::DistinctCount => Expr::distinct_count(series.series),
        };
        Ok(ExprVal {
            expr,
            origin: ExprOrigin::Compound,
            nodes,
            depth,
            payload_bytes: TickCount(payload_bytes),
        })
    }
}

impl RyoData {
    /// Extract a capture `NodeVar` from `self` (`Glob`, `Selector`, `Cross`, `Reachable`, or `Branch`).
    pub(crate) fn cursor_var_lookup(&self) -> VarLookup {
        match self {
            Self::Glob(glob) => VarLookup::Found(glob.cursor_var),
            Self::Selector(sel) => VarLookup::Found(sel.cursor_var),
            Self::Cross(cross) => VarLookup::Found(cross.cursor_var()),
            Self::Reachable(reach) => VarLookup::Found(reach.cursor_var),
            Self::Branch(branch) => VarLookup::Found(branch.as_ref().target.cursor_var),
            Self::Select
            | Self::Lang(_)
            | Self::PropRef(..)
            | Self::Expr(_)
            | Self::Modifier(..)
            | Self::Series(_)
            | Self::Cond(_)
            | Self::Query(_)
            | Self::Suppress(_)
            | Self::FlowStepOp(_)
            | Self::FlowSelector(_)
            | Self::Callable(_) => VarLookup::NotHandle,
        }
    }
}
