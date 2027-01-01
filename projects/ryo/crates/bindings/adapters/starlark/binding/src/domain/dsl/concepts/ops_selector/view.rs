//! Pure borrowed view executing `Selector`, `Branch`, and `StarCross` methods onto persistent `SelectorStep` chains.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::view::ArgsView;
use super::super::ir_call::types::{
    ArgIdx, ArgLookup, BoundaryMethod, BranchMethod, CallInput, EmitMethod, NavMethodKind, RyoData,
    SelectorMethod,
};
use super::super::ir_expr::types::ExprOrigin;
use super::super::ir_handle::types::{
    BranchSealKind, SelectorFootprint, SelectorStep, StarAxis, StarBoundary, StarBranch, StarCross,
    StarPath, StarReachable, StarSelector, StarStage, StepHandle,
};
use super::super::ir_ids::types::{ArgIndex, StarAttr, TickCount};
use super::super::ir_ops::types::LowerLimitKind;
use super::super::ir_ops::view::{BudgetView, FaultView, StageBranchView, SuppressionView};
use super::super::materialize::view::{MaterializeView, SelectorCostView};
use super::super::ops_cross::types::{CountMode, CrossLeftSource, CrossMatchKind, HasNoMode};
use super::super::ops_cross::view::{CrossKeyArgsView, OpsCrossView};
use super::super::ops_nav::view::OpsNavView;
use super::super::pred_apply::view::{PredApplyView, PredBytesView};
use super::super::pred_args::types::SpanSide;
use super::super::pred_args::view::PredArgsView;
use super::super::value_text::constants as val_const;
use super::types::{GraphEndpoints, GraphOpKind, HasPathExprPolicy};
use ryo::query::select::{CrossSelector, Kinds, NodeVar};

/// Pure borrowed view executing `Selector`, `Branch`, and cross-file methods from `CallInput`.
#[derive(Clone, Copy)]
pub(crate) struct OpsSelectorView<'a>(pub(crate) &'a CallInput<'a>);

impl OpsSelectorView<'_> {
    /// Apply one linear navigation step onto `sel` via O(1) persistent step chaining within `budget`.
    fn step_star_selector(
        self,
        mut sel: StarSelector,
        nav_kind: NavMethodKind,
        new_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        let next_nodes = BudgetView(sel.node_count)
            .add_within_limit(TickCount(1_usize), LowerLimitKind::Nodes)?;
        let pred_stage = if sel.stage == StarStage::Line {
            StarStage::Line
        } else {
            StarStage::Ast
        };
        let nav = OpsNavView(self.0).parse_nav_step(
            nav_kind,
            sel.cursor_var,
            new_var,
            pred_stage,
            sel.cond_count,
            budget,
        )?;
        if sel.stage == StarStage::Line {
            if !matches!(nav.axis, StarAxis::Prev | StarAxis::Next) {
                return Err(FaultView(StarAttr(val_const::ERR_LINE_NAV_AXIS)).into_error());
            }
            if !matches!(nav.path, StarPath::Direct) {
                return Err(FaultView(StarAttr(val_const::ERR_LINE_NAV_PATH)).into_error());
            }
            if nav.kinds != Kinds::wildcard() {
                return Err(FaultView(StarAttr(val_const::ERR_LINE_NAV_KIND)).into_error());
            }
        }
        let target_kinds = nav.kinds;
        let compiled_preds = PredApplyView(pred_stage).compile_inline_preds(new_var, nav.preds)?;
        let pred_view = PredBytesView(&compiled_preds);
        let pred_bytes = pred_view.bytes();
        let next_conds = BudgetView(sel.cond_count)
            .add_within_limit(pred_view.cond_count(), LowerLimitKind::Conds)?;
        let axis_bytes = match &nav.axis {
            StarAxis::Field(name) => name.0.len(),
            StarAxis::Child
            | StarAxis::Contains
            | StarAxis::Parent
            | StarAxis::Nearest
            | StarAxis::Ancestor
            | StarAxis::After
            | StarAxis::Before
            | StarAxis::Prev
            | StarAxis::Next
            | StarAxis::Prior
            | StarAxis::Leading
            | StarAxis::Declaration
            | StarAxis::Shadowed => 0_usize,
        };
        let path_bytes = nav.path.payload_bytes().0;
        let step_added = pred_bytes
            .0
            .saturating_add(nav.kind_bytes.0)
            .saturating_add(axis_bytes)
            .saturating_add(path_bytes)
            .saturating_add(constants::STEP_HANDLE_BYTES);
        if step_added > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        sel.step = StepHandle::from(SelectorStep::Nav {
            prev: sel.step.clone(),
            axis: nav.axis,
            key: nav.key,
            path: nav.path,
            kinds: target_kinds,
            new_var,
            preds: compiled_preds,
        });
        sel.cursor_var = new_var;
        sel.node_count = next_nodes;
        sel.cond_count = next_conds;
        sel.payload_bytes = TickCount(sel.payload_bytes.0.saturating_add(step_added));
        sel.step_bytes = TickCount(step_added);
        Ok(sel)
    }

    /// Apply `.is_first()`, `.is_last()`, or `.is_only()` onto `sel` within `budget`.
    fn apply_star_boundary(
        self,
        mut sel: StarSelector,
        boundary: BoundaryMethod,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        let step_size = constants::STEP_HANDLE_BYTES;
        if step_size > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        let (kind, added) = match boundary {
            BoundaryMethod::First => {
                args.check_max_pos(ArgIndex(0_usize), val_const::CTX_IS_FIRST)?;
                args.check_no_kwargs(val_const::CTX_IS_FIRST)?;
                (StarBoundary::First, TickCount(1_usize))
            }
            BoundaryMethod::Last => {
                args.check_max_pos(ArgIndex(0_usize), val_const::CTX_IS_LAST)?;
                args.check_no_kwargs(val_const::CTX_IS_LAST)?;
                (StarBoundary::Last, TickCount(1_usize))
            }
            BoundaryMethod::Only => {
                args.check_max_pos(ArgIndex(0_usize), val_const::CTX_IS_ONLY)?;
                args.check_no_kwargs(val_const::CTX_IS_ONLY)?;
                (StarBoundary::Only, TickCount(2_usize))
            }
        };
        sel.step = StepHandle::from(SelectorStep::Boundary {
            prev: sel.step.clone(),
            boundary: kind,
        });
        sel.node_count =
            BudgetView(sel.node_count).add_within_limit(added, LowerLimitKind::Nodes)?;
        sel.payload_bytes = TickCount(sel.payload_bytes.0.saturating_add(step_size));
        sel.step_bytes = TickCount(step_size);
        Ok(sel)
    }

    /// Attach `.no(*branches)` onto `sel` via strict two-phase whole-call preflight BEFORE allocating any `StepHandle`.
    fn apply_star_no(
        self,
        mut sel: StarSelector,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        let args = ArgsView(self.0);
        args.check_no_kwargs(val_const::CTX_NO)?;
        if self.0.pos.is_empty() {
            return Err(FaultView(StarAttr(val_const::ERR_NO_EMPTY)).into_error());
        }
        let step_size = constants::STEP_HANDLE_BYTES;
        let mut pre_nodes = sel.node_count;
        let mut pre_conds = sel.cond_count;
        let mut pre_fields = sel.field_count;
        let mut pre_step_bytes = 0_usize;
        for &arg_idx in &self.0.pos {
            let branch_ref = args.unpack_branch(arg_idx, val_const::CTX_NO)?;
            if branch_ref.seal != BranchSealKind::Default {
                return Err(FaultView(StarAttr(val_const::ERR_NO_FIRST_LAST)).into_error());
            }
            StageBranchView(sel.stage).check_branch_axis(branch_ref)?;
            pre_step_bytes = pre_step_bytes.saturating_add(step_size);
            if pre_step_bytes > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            pre_nodes = BudgetView(pre_nodes)
                .add_within_limit(branch_ref.target.node_count, LowerLimitKind::Nodes)?;
            pre_conds = BudgetView(pre_conds)
                .add_within_limit(branch_ref.target.cond_count, LowerLimitKind::Conds)?;
            pre_fields = BudgetView(pre_fields)
                .add_within_limit(branch_ref.target.field_count, LowerLimitKind::Fields)?;
        }
        sel.step_bytes = TickCount(0_usize);
        self.0.pos.iter().try_fold(sel, |mut acc, &arg_idx| {
            let branch = args.unpack_branch_handle(arg_idx, val_const::CTX_NO)?;
            let branch_ref = branch.as_ref();
            acc.node_count = BudgetView(acc.node_count)
                .add_within_limit(branch_ref.target.node_count, LowerLimitKind::Nodes)?;
            acc.cond_count = BudgetView(acc.cond_count)
                .add_within_limit(branch_ref.target.cond_count, LowerLimitKind::Conds)?;
            acc.field_count = BudgetView(acc.field_count)
                .add_within_limit(branch_ref.target.field_count, LowerLimitKind::Fields)?;
            acc.payload_bytes = TickCount(
                acc.payload_bytes
                    .0
                    .saturating_add(branch_ref.target.payload_bytes.0)
                    .saturating_add(step_size),
            );
            acc.step_bytes = TickCount(acc.step_bytes.0.saturating_add(step_size));
            acc.step = StepHandle::from(SelectorStep::NoBranch {
                prev: acc.step.clone(),
                branch,
            });
            Ok(acc)
        })
    }

    /// Attach `.count(branch, threshold)` onto `sel` via O(1) persistent step links within `budget`.
    fn apply_star_count(
        self,
        mut sel: StarSelector,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        if constants::STEP_HANDLE_BYTES > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(2_usize), val_const::CTX_COUNT)?;
        args.reject_unknown_kwargs(
            &[val_const::KW_BRANCH, val_const::KW_THRESHOLD],
            val_const::CTX_COUNT,
        )?;
        let branch_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_BRANCH,
            val_const::CTX_COUNT,
        )?;
        let thresh_idx = args.require_arg(
            ArgIndex(1_usize),
            val_const::KW_THRESHOLD,
            val_const::CTX_COUNT,
        )?;
        let branch = args.unpack_branch_handle(branch_idx, val_const::CTX_COUNT)?;
        let branch_ref = branch.as_ref();
        if branch_ref.seal != BranchSealKind::Default {
            return Err(FaultView(StarAttr(val_const::ERR_COUNT_FIRST_LAST)).into_error());
        }
        StageBranchView(sel.stage).check_branch_axis(branch_ref)?;
        let bound = PredArgsView(self.0).parse_edge_count_bound(thresh_idx)?;
        let step_size = constants::STEP_HANDLE_BYTES;
        sel.node_count = BudgetView(sel.node_count)
            .add_within_limit(branch_ref.target.node_count, LowerLimitKind::Nodes)?;
        sel.cond_count = BudgetView(sel.cond_count)
            .add_within_limit(branch_ref.target.cond_count, LowerLimitKind::Conds)?;
        sel.field_count = BudgetView(sel.field_count)
            .add_within_limit(branch_ref.target.field_count, LowerLimitKind::Fields)?;
        sel.payload_bytes = TickCount(
            sel.payload_bytes
                .0
                .saturating_add(branch_ref.target.payload_bytes.0)
                .saturating_add(step_size),
        );
        sel.step_bytes = TickCount(step_size);
        sel.step = StepHandle::from(SelectorStep::CountBranch {
            prev: sel.step.clone(),
            branch,
            bound,
        });
        Ok(sel)
    }

    /// Zero-allocation Phase-1 preflight validating ALL variadic `.has(*args)` items BEFORE cloning or linking.
    fn preflight_has_args(
        self,
        sel: &StarSelector,
        policy: HasPathExprPolicy,
        budget: DslByteBudget,
    ) -> Result<(), DslError> {
        let args = ArgsView(self.0);
        let step_size = constants::STEP_HANDLE_BYTES;
        let mut pre_nodes = sel.node_count;
        let mut pre_conds = sel.cond_count;
        let mut pre_fields = sel.field_count;
        let mut pre_step_bytes = 0_usize;
        for &arg_idx in &self.0.pos {
            match args.unpack_ryo(arg_idx, val_const::CTX_HAS)? {
                RyoData::Branch(branch) => {
                    let branch_ref = branch.as_ref();
                    StageBranchView(sel.stage).check_branch_axis(branch_ref)?;
                    pre_step_bytes = pre_step_bytes.saturating_add(step_size);
                    pre_nodes = BudgetView(pre_nodes)
                        .add_within_limit(branch_ref.target.node_count, LowerLimitKind::Nodes)?;
                    pre_conds = BudgetView(pre_conds)
                        .add_within_limit(branch_ref.target.cond_count, LowerLimitKind::Conds)?;
                    pre_fields = BudgetView(pre_fields)
                        .add_within_limit(branch_ref.target.field_count, LowerLimitKind::Fields)?;
                }
                RyoData::Cond(cond) => {
                    pre_step_bytes = pre_step_bytes
                        .saturating_add(cond.payload_bytes.0.saturating_add(step_size));
                    pre_conds = BudgetView(pre_conds)
                        .add_within_limit(TickCount(1_usize), LowerLimitKind::Conds)?;
                }
                RyoData::Expr(val) if policy == HasPathExprPolicy::AllowPathExpr => {
                    if !matches!(val.origin, ExprOrigin::Flow(_)) {
                        return Err(FaultView(StarAttr(val_const::ERR_HAS_ITEM)).into_error());
                    }
                    pre_step_bytes = pre_step_bytes
                        .saturating_add(val.payload_bytes.0.saturating_add(step_size));
                    pre_conds = BudgetView(pre_conds)
                        .add_within_limit(TickCount(1_usize), LowerLimitKind::Conds)?;
                }
                RyoData::Select
                | RyoData::Lang(_)
                | RyoData::Glob(_)
                | RyoData::Selector(_)
                | RyoData::Cross(_)
                | RyoData::Reachable(_)
                | RyoData::PropRef(..)
                | RyoData::Expr(_)
                | RyoData::Modifier(..)
                | RyoData::Series(_)
                | RyoData::Query(_)
                | RyoData::Suppress(_)
                | RyoData::FlowStepOp(_)
                | RyoData::FlowSelector(_)
                | RyoData::Callable(_) => {
                    return Err(FaultView(StarAttr(val_const::ERR_HAS_ITEM)).into_error());
                }
            }
            if pre_step_bytes > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(())
    }

    /// Attach one already-preflighted `.has(...)` positional argument onto `sel` via O(1) persistent step links.
    fn attach_one_has_arg(
        self,
        mut sel: StarSelector,
        arg_idx: ArgIdx,
        owner_var: NodeVar,
        policy: HasPathExprPolicy,
    ) -> Result<StarSelector, DslError> {
        let step_size = constants::STEP_HANDLE_BYTES;
        match ArgsView(self.0).unpack_ryo(arg_idx, val_const::CTX_HAS)? {
            RyoData::Branch(branch) => {
                let branch_ref = branch.as_ref();
                sel.node_count = BudgetView(sel.node_count)
                    .add_within_limit(branch_ref.target.node_count, LowerLimitKind::Nodes)?;
                sel.cond_count = BudgetView(sel.cond_count)
                    .add_within_limit(branch_ref.target.cond_count, LowerLimitKind::Conds)?;
                sel.field_count = BudgetView(sel.field_count)
                    .add_within_limit(branch_ref.target.field_count, LowerLimitKind::Fields)?;
                sel.payload_bytes = TickCount(
                    sel.payload_bytes
                        .0
                        .saturating_add(branch_ref.target.payload_bytes.0)
                        .saturating_add(step_size),
                );
                sel.step_bytes = TickCount(sel.step_bytes.0.saturating_add(step_size));
                sel.step = StepHandle::from(SelectorStep::HasBranch {
                    prev: sel.step.clone(),
                    branch: branch.clone(),
                });
            }
            RyoData::Cond(cond) => {
                let cond_bytes = cond.payload_bytes.0.saturating_add(step_size);
                sel.cond_count = BudgetView(sel.cond_count)
                    .add_within_limit(TickCount(1_usize), LowerLimitKind::Conds)?;
                sel.payload_bytes = TickCount(sel.payload_bytes.0.saturating_add(cond_bytes));
                sel.step_bytes = TickCount(sel.step_bytes.0.saturating_add(cond_bytes));
                sel.step = StepHandle::from(SelectorStep::Check {
                    prev: sel.step.clone(),
                    cond: Box::new(cond.cond.clone()),
                });
            }
            RyoData::Expr(val) if policy == HasPathExprPolicy::AllowPathExpr => {
                let ExprOrigin::Flow(flow) = &val.origin else {
                    return Err(FaultView(StarAttr(val_const::ERR_HAS_ITEM)).into_error());
                };
                let flow_bytes = val.payload_bytes.0.saturating_add(step_size);
                sel.cond_count = BudgetView(sel.cond_count)
                    .add_within_limit(TickCount(1_usize), LowerLimitKind::Conds)?;
                sel.payload_bytes = TickCount(sel.payload_bytes.0.saturating_add(flow_bytes));
                sel.step_bytes = TickCount(sel.step_bytes.0.saturating_add(flow_bytes));
                sel.step = StepHandle::from(SelectorStep::Flow {
                    prev: sel.step.clone(),
                    owner: owner_var,
                    flow: flow.clone(),
                });
            }
            RyoData::Select
            | RyoData::Lang(_)
            | RyoData::Glob(_)
            | RyoData::Selector(_)
            | RyoData::Cross(_)
            | RyoData::Reachable(_)
            | RyoData::PropRef(..)
            | RyoData::Expr(_)
            | RyoData::Modifier(..)
            | RyoData::Series(_)
            | RyoData::Query(_)
            | RyoData::Suppress(_)
            | RyoData::FlowStepOp(_)
            | RyoData::FlowSelector(_)
            | RyoData::Callable(_) => {
                return Err(FaultView(StarAttr(val_const::ERR_HAS_ITEM)).into_error());
            }
        }
        Ok(sel)
    }

    /// Attach `.has(*branches_or_conds)` onto `sel` via strict two-phase whole-call preflight within `budget`.
    fn apply_star_has(
        self,
        mut sel: StarSelector,
        policy: HasPathExprPolicy,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        ArgsView(self.0).check_no_kwargs(val_const::CTX_HAS)?;
        if self.0.pos.is_empty() {
            return Err(FaultView(StarAttr(val_const::ERR_HAS_EMPTY)).into_error());
        }
        self.preflight_has_args(&sel, policy, budget)?;
        let owner_var = sel.cursor_var;
        sel.step_bytes = TickCount(0_usize);
        self.0.pos.iter().try_fold(sel, |acc, &arg_idx| {
            self.attach_one_has_arg(acc, arg_idx, owner_var, policy)
        })
    }

    /// Apply an emission or span projection method onto `sel` within `budget`.
    fn apply_emit_method(
        self,
        mut sel: StarSelector,
        method: EmitMethod,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        let step_size = constants::STEP_HANDLE_BYTES;
        if step_size > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        match method {
            EmitMethod::Emit => {
                args.check_max_pos(ArgIndex(1_usize), val_const::CTX_EMIT)?;
                args.reject_unknown_kwargs(&[val_const::KW_VAR], val_const::CTX_EMIT)?;
                let var_idx =
                    args.require_arg(ArgIndex(0_usize), val_const::KW_VAR, val_const::CTX_EMIT)?;
                let target = args.unpack_var_id(var_idx, val_const::CTX_EMIT)?;
                sel.step = StepHandle::from(SelectorStep::Emit {
                    prev: sel.step.clone(),
                    var: target,
                });
                sel.primary_var = target;
            }
            EmitMethod::EmitLine => {
                args.check_max_pos(ArgIndex(0_usize), val_const::CTX_EMIT_LINE)?;
                args.check_no_kwargs(val_const::CTX_EMIT_LINE)?;
                sel.step = StepHandle::from(SelectorStep::EmitLine {
                    prev: sel.step.clone(),
                    var: sel.primary_var,
                });
            }
            EmitMethod::EmitFirst => {
                args.check_max_pos(ArgIndex(0_usize), val_const::CTX_EMIT_FIRST)?;
                args.check_no_kwargs(val_const::CTX_EMIT_FIRST)?;
                sel.step = StepHandle::from(SelectorStep::EmitFirst {
                    prev: sel.step.clone(),
                    var: sel.primary_var,
                });
            }
            EmitMethod::Keyed => {
                args.check_max_pos(ArgIndex(1_usize), val_const::CTX_KEYED)?;
                args.reject_unknown_kwargs(&[val_const::KW_KEY], val_const::CTX_KEYED)?;
                let key_idx =
                    args.require_arg(ArgIndex(0_usize), val_const::KW_KEY, val_const::CTX_KEYED)?;
                let key = args.unpack_var_id(key_idx, val_const::CTX_KEYED)?;
                sel.step = StepHandle::from(SelectorStep::Keyed {
                    prev: sel.step.clone(),
                    primary: sel.primary_var,
                    key,
                });
            }
            EmitMethod::Span => {
                args.check_max_pos(ArgIndex(2_usize), val_const::CTX_SPAN)?;
                args.reject_unknown_kwargs(
                    &[val_const::KW_START, val_const::KW_END],
                    val_const::CTX_SPAN,
                )?;
                let start_idx =
                    args.require_arg(ArgIndex(0_usize), val_const::KW_START, val_const::CTX_SPAN)?;
                let end_idx =
                    args.require_arg(ArgIndex(1_usize), val_const::KW_END, val_const::CTX_SPAN)?;
                let pred_args = PredArgsView(self.0);
                let start = pred_args.unpack_span_bound(start_idx, SpanSide::Start)?;
                let end = pred_args.unpack_span_bound(end_idx, SpanSide::End)?;
                sel.step = StepHandle::from(SelectorStep::Span {
                    prev: sel.step.clone(),
                    primary: sel.primary_var,
                    start,
                    end,
                });
            }
        }
        sel.payload_bytes = TickCount(sel.payload_bytes.0.saturating_add(step_size));
        sel.step_bytes = TickCount(step_size);
        Ok(sel)
    }

    /// Parse required `(from_, to)` graph vertex arguments for `.cycles` or `.reachable`.
    fn parse_graph_endpoints(
        self,
        cursor_var: NodeVar,
        kind: GraphOpKind,
        budget: DslByteBudget,
    ) -> Result<GraphEndpoints, DslError> {
        let (ctx, missing_from, missing_to) = match kind {
            GraphOpKind::Cycles => (
                val_const::CTX_CYCLES,
                val_const::ERR_CYCLES_FROM,
                val_const::ERR_CYCLES_TO,
            ),
            GraphOpKind::Reachable => (
                val_const::CTX_REACHABLE,
                val_const::ERR_REACHABLE_FROM,
                val_const::ERR_REACHABLE_TO,
            ),
        };
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(0_usize), ctx)?;
        args.reject_unknown_kwargs(&[val_const::KW_FROM, val_const::KW_TO], ctx)?;
        let ArgLookup::Present(from_idx) = self.0.named_at(val_const::KW_FROM) else {
            return Err(FaultView(StarAttr(missing_from)).into_error());
        };
        let ArgLookup::Present(to_idx) = self.0.named_at(val_const::KW_TO) else {
            return Err(FaultView(StarAttr(missing_to)).into_error());
        };
        let key_args = CrossKeyArgsView(self.0);
        let pre_from = key_args.preflight_key_side(from_idx, budget)?.0;
        let pre_to = key_args
            .preflight_key_side(to_idx, DslByteBudget(budget.0.saturating_sub(pre_from)))?
            .0;
        if pre_from.saturating_add(pre_to) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let from = key_args.parse_key_side(from_idx, cursor_var, budget)?;
        let rem = DslByteBudget(budget.0.saturating_sub(from.payload_bytes.0));
        let to = key_args.parse_key_side(to_idx, cursor_var, rem)?;
        let payload_bytes = TickCount(from.payload_bytes.0.saturating_add(to.payload_bytes.0));
        if payload_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(GraphEndpoints {
            from: from.side,
            to: to.side,
            payload_bytes,
        })
    }

    /// Append `.with_fields(...)` payload columns while enforcing the lower-node and byte budgets.
    fn invoke_with_fields(
        self,
        sel: &StarSelector,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let step_size = constants::STEP_HANDLE_BYTES;
        if step_size > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let added = PredArgsView(self.0).parse_payload_fields(
            sel.field_count,
            DslByteBudget(budget.0.saturating_sub(step_size)),
        )?;
        let next_count = BudgetView(sel.field_count)
            .add_within_limit(TickCount(added.len()), LowerLimitKind::Fields)?;
        let added_bytes = added.iter().fold(step_size, |acc, field| {
            acc.saturating_add(field.payload_bytes.0)
        });
        if added_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let mut next = sel.clone();
        next.step = StepHandle::from(SelectorStep::WithFields {
            prev: sel.step.clone(),
            fields: added,
        });
        next.field_count = next_count;
        next.payload_bytes = TickCount(next.payload_bytes.0.saturating_add(added_bytes));
        next.step_bytes = TickCount(added_bytes);
        Ok(RyoData::from(next))
    }

    /// Apply `.flow_void()` on a single-file `StarSelector` within `budget`.
    fn invoke_flow_void(
        self,
        sel: &StarSelector,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let step_size = constants::STEP_HANDLE_BYTES;
        if step_size > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(0_usize), val_const::CTX_FLOW_VOID)?;
        args.check_no_kwargs(val_const::CTX_FLOW_VOID)?;
        let mut next = sel.clone();
        next.cond_count = BudgetView(next.cond_count)
            .add_within_limit(TickCount(1_usize), LowerLimitKind::Conds)?;
        next.payload_bytes = TickCount(next.payload_bytes.0.saturating_add(step_size));
        next.step_bytes = TickCount(step_size);
        next.step = StepHandle::from(SelectorStep::FlowVoid {
            prev: sel.step.clone(),
            var: next.cursor_var,
        });
        Ok(RyoData::from(next))
    }

    /// Materialize a graph selector (`.cycles` or `.reachable`) AFTER full arena-cost preflight within `budget`.
    fn invoke_graph_method(
        self,
        sel: &StarSelector,
        kind: GraphOpKind,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let src_fp = SelectorCostView(sel).footprint();
        let wrapper_overhead = if kind == GraphOpKind::Cycles {
            constants::MATERIALIZED_CROSS_OVERHEAD
        } else {
            size_of::<StarReachable>()
        };
        let base_bytes = src_fp.bytes.0.saturating_add(wrapper_overhead);
        if base_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let ep_budget = DslByteBudget(budget.0.saturating_sub(base_bytes));
        let endpoints = self.parse_graph_endpoints(sel.cursor_var, kind, ep_budget)?;
        let total_bytes = TickCount(base_bytes.saturating_add(endpoints.payload_bytes.0));
        if total_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let footprint = SelectorFootprint {
            nodes: src_fp.nodes,
            conds: src_fp.conds,
            fields: src_fp.fields,
            bytes: total_bytes,
        };
        let materialized = MaterializeView(sel).materialize()?;
        match kind {
            GraphOpKind::Cycles => Ok(RyoData::from(StarCross::Cross {
                selector: Box::new(CrossSelector::cycles(
                    materialized,
                    endpoints.from,
                    endpoints.to,
                )),
                cursor_var: sel.cursor_var,
                cross_field_count: TickCount(0_usize),
                cross_field_backing: TickCount(0_usize),
                footprint,
            })),
            GraphOpKind::Reachable => Ok(RyoData::from(StarReachable {
                edges: materialized,
                from: endpoints.from,
                to: endpoints.to,
                cursor_var: sel.cursor_var,
                footprint,
            })),
        }
    }

    /// Execute a method bound on a single-file `StarSelector` within `budget`.
    pub(crate) fn invoke_selector(
        self,
        sel: &StarSelector,
        method: SelectorMethod,
        new_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let cross = OpsCrossView(self.0);
        match method {
            SelectorMethod::WithFields => self.invoke_with_fields(sel, budget),
            SelectorMethod::Suppress => {
                let policy = ArgsView(self.0).unpack_suppress_arg(budget)?;
                let suppress_bytes = SuppressionView(&policy)
                    .payload_bytes()
                    .0
                    .saturating_add(constants::STEP_HANDLE_BYTES);
                if suppress_bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let mut next = sel.clone();
                next.step = StepHandle::from(SelectorStep::Suppress {
                    prev: sel.step.clone(),
                    policy: Box::new(policy),
                });
                next.payload_bytes = TickCount(next.payload_bytes.0.saturating_add(suppress_bytes));
                next.step_bytes = TickCount(suppress_bytes);
                Ok(RyoData::from(next))
            }
            SelectorMethod::Has => {
                if cross.classify_has_no_mode() == HasNoMode::CrossFile {
                    return cross.invoke_cross_match(
                        CrossLeftSource::Selector(sel),
                        CrossMatchKind::Matching,
                        budget,
                    );
                }
                Ok(RyoData::from(self.apply_star_has(
                    sel.clone(),
                    HasPathExprPolicy::AllowPathExpr,
                    budget,
                )?))
            }
            SelectorMethod::No => {
                if cross.classify_has_no_mode() == HasNoMode::CrossFile {
                    return cross.invoke_cross_match(
                        CrossLeftSource::Selector(sel),
                        CrossMatchKind::Without,
                        budget,
                    );
                }
                Ok(RyoData::from(self.apply_star_no(sel.clone(), budget)?))
            }
            SelectorMethod::Count => {
                if cross.classify_count_mode() == CountMode::RepoBy {
                    return cross.invoke_count_by(CrossLeftSource::Selector(sel), budget);
                }
                Ok(RyoData::from(self.apply_star_count(sel.clone(), budget)?))
            }
            SelectorMethod::Cycles => self.invoke_graph_method(sel, GraphOpKind::Cycles, budget),
            SelectorMethod::Reachable => {
                self.invoke_graph_method(sel, GraphOpKind::Reachable, budget)
            }
            SelectorMethod::Nav(nav_kind) => Ok(RyoData::from(self.step_star_selector(
                sel.clone(),
                nav_kind,
                new_var,
                budget,
            )?)),
            SelectorMethod::Boundary(boundary) => Ok(RyoData::from(self.apply_star_boundary(
                sel.clone(),
                boundary,
                budget,
            )?)),
            SelectorMethod::FlowVoid => self.invoke_flow_void(sel, budget),
            SelectorMethod::Emit(emit) => Ok(RyoData::from(self.apply_emit_method(
                sel.clone(),
                emit,
                budget,
            )?)),
        }
    }

    /// Execute a method bound on a `StarBranch` within `budget`.
    pub(crate) fn invoke_branch(
        self,
        branch: &StarBranch,
        method: BranchMethod,
        new_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        let mut next = branch.clone();
        match method {
            BranchMethod::Nav(nav_kind) => {
                next.target =
                    self.step_star_selector(next.target.clone(), nav_kind, new_var, budget)?;
            }
            BranchMethod::First => {
                args.check_max_pos(ArgIndex(0_usize), val_const::KW_FIRST)?;
                args.check_no_kwargs(val_const::KW_FIRST)?;
                next.seal = BranchSealKind::First;
                next.target.step_bytes = TickCount(128_usize);
            }
            BranchMethod::Last => {
                args.check_max_pos(ArgIndex(0_usize), val_const::CTX_LAST)?;
                args.check_no_kwargs(val_const::CTX_LAST)?;
                next.seal = BranchSealKind::Last;
                next.target.step_bytes = TickCount(128_usize);
            }
            BranchMethod::Has => {
                next.target = self.apply_star_has(
                    next.target.clone(),
                    HasPathExprPolicy::BranchOrCondOnly,
                    budget,
                )?;
            }
            BranchMethod::No => {
                next.target = self.apply_star_no(next.target.clone(), budget)?;
            }
            BranchMethod::Count => {
                next.target = self.apply_star_count(next.target.clone(), budget)?;
            }
            BranchMethod::Boundary(boundary) => {
                next.target = self.apply_star_boundary(next.target.clone(), boundary, budget)?;
            }
        }
        Ok(RyoData::from(next))
    }
}
