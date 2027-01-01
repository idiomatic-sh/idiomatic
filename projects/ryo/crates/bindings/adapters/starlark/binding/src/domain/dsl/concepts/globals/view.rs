//! Pure borrowed view executing `query(...)`, modifiers, branch starters, scalar transforms, and series helpers.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::types::{KwargRole, ReservedKwargs};
use super::super::args::view::{ArgsView, KwargRoleView};
use super::super::globals_policy::view::GlobalsPolicyView;
use super::super::ir_call::types::{
    ArgIdx, ArgLookup, ArgNode, CallInput, GlobalFn, MultiScalar, NavMethodKind, PatternScalar,
    RyoData, SeriesGlobal, SimpleUnaryScalar,
};
use super::super::ir_expr::types::{ExprOrigin, ExprVal, ModifierOp, SeriesVal};
use super::super::ir_handle::types::{
    BranchMetaHandle, BranchSealKind, MaterializedQuery, QueryHandle, SelectorFootprint,
    SelectorSeed, SelectorStep, StarBranch, StarBranchKey, StarBranchMeta, StarSelector, StarStage,
    StepHandle,
};
use super::super::ir_ids::types::{ArenaDepth, ArgIndex, StarAttr, TickCount};
use super::super::ir_ops::types::{BinaryExprOp, BinarySeriesOp, LowerLimitKind, SeriesAggOp};
use super::super::ir_ops::view::{
    BudgetView, ExprOpsView, FaultView, ModifierPayloadView, SuppressionView, TupleExprView,
};
use super::super::ops_nav::types::{NavAxisPlan, NavKindReq, NavPreflightCtx, NavVerbPlan};
use super::super::ops_nav::view::{NavAxisPlanView, OpsNavView};
use super::super::path_args::view::PathArgsView;
use super::super::pred_apply::view::{PredApplyView, PredBytesView};
use super::super::pred_args::view::PredArgsView;
use super::super::value_text::constants as val_const;
use super::super::vocab::view::VocabView;
use super::types::BranchStarterPlan;
use ryo::query::select::{Arm, Expr, Kinds, NodeVar, Query, Selector, WindowSeries};

/// Pure `Copy` view accumulating one arm's [`SelectorFootprint`] onto a running query total, enforcing bytes FIRST.
#[derive(Clone, Copy)]
struct QueryPreflightView(SelectorFootprint);

impl QueryPreflightView {
    /// Add `est` onto `self.0` checking native byte budget BEFORE node/cond/field count caps.
    fn add_arm(
        self,
        est: SelectorFootprint,
        budget: DslByteBudget,
    ) -> Result<SelectorFootprint, DslError> {
        let next_bytes = self.0.bytes.0.saturating_add(est.bytes.0);
        if next_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let next_nodes = self.0.nodes.0.saturating_add(est.nodes.0);
        let next_conds = self.0.conds.0.saturating_add(est.conds.0);
        let next_fields = self.0.fields.0.saturating_add(est.fields.0);
        if next_nodes > constants::MAX_LOWER_NODES
            || next_conds > constants::MAX_LOWER_CONDS
            || next_fields > constants::MAX_LOWER_FIELDS
        {
            return Err(FaultView(StarAttr(constants::ERR_LOWER_NODES)).into_error());
        }
        Ok(SelectorFootprint {
            bytes: TickCount(next_bytes),
            nodes: TickCount(next_nodes),
            conds: TickCount(next_conds),
            fields: TickCount(next_fields),
        })
    }
}

/// Pure borrowed view executing top-level query-DSL global functions from `CallInput`.
#[derive(Clone, Copy)]
pub(crate) struct GlobalsView<'a>(pub(crate) &'a CallInput<'a>);

impl<'a> GlobalsView<'a> {
    /// Execute one top-level native global function call within `budget`.
    pub(crate) fn invoke_global(
        self,
        func: GlobalFn,
        new_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        match func {
            GlobalFn::Query => self.invoke_query(budget),
            GlobalFn::Mod(op) => self.invoke_modifier(op, budget),
            GlobalFn::Branch(nav_kind) => self.invoke_branch_starter(nav_kind, new_var, budget),
            GlobalFn::UnaryScalar(op) => self.invoke_simple_unary_scalar(op, budget),
            GlobalFn::PatternScalar(op) => self.invoke_pattern_scalar(op, budget),
            GlobalFn::Scalar(op) => self.invoke_multi_scalar(op, budget),
            GlobalFn::Series(op) => self.invoke_series_helper(op, budget),
            GlobalFn::Policy(op) => GlobalsPolicyView(self.0).invoke_cfg_and_policy(op, budget),
        }
    }

    /// Phase-1 preflight over positive `query(match = ...)` arms enforcing bytes FIRST, then node/cond/field caps.
    fn preflight_match_arms(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<SelectorFootprint, DslError> {
        let args = ArgsView(self.0);
        let init = SelectorFootprint {
            bytes: TickCount(0_usize),
            nodes: TickCount(0_usize),
            conds: TickCount(0_usize),
            fields: TickCount(0_usize),
        };
        if let ArgNode::List(items) = self.0.node(idx)? {
            if items.is_empty() {
                return Err(FaultView(context)
                    .with_detail(StarAttr(val_const::ERR_SELECTOR_LIST_NON_EMPTY)));
            }
            return items.iter().try_fold(init, |acc, &child| {
                QueryPreflightView(acc).add_arm(args.estimate_query_arm(child, context)?, budget)
            });
        }
        QueryPreflightView(init).add_arm(args.estimate_query_arm(idx, context)?, budget)
    }

    /// Phase-1 preflight over `unless` exclusion selectors accumulating onto positive arm bytes, nodes, conds, and fields.
    fn preflight_unless_selectors(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
        prior: SelectorFootprint,
        budget: DslByteBudget,
    ) -> Result<SelectorFootprint, DslError> {
        let args = ArgsView(self.0);
        if let ArgNode::List(items) = self.0.node(idx)? {
            if items.is_empty() {
                return Err(FaultView(context)
                    .with_detail(StarAttr(val_const::ERR_SELECTOR_LIST_NON_EMPTY)));
            }
            return items.iter().try_fold(prior, |acc, &child| {
                QueryPreflightView(acc)
                    .add_arm(args.estimate_unless_selector(child, context)?, budget)
            });
        }
        QueryPreflightView(prior).add_arm(args.estimate_unless_selector(idx, context)?, budget)
    }

    /// Phase-2 materialize already-preflighted positive arms for `query(match = ...)`.
    fn materialize_match_arms(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<Vec<Arm>, DslError> {
        let args = ArgsView(self.0);
        if let ArgNode::List(items) = self.0.node(idx)? {
            return items
                .iter()
                .map(|&child| args.unpack_query_arm(child, context))
                .collect();
        }
        Ok(vec![args.unpack_query_arm(idx, context)?])
    }

    /// Phase-2 materialize already-preflighted `unless` exclusion selectors.
    fn materialize_unless_selectors(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<Vec<Selector>, DslError> {
        let args = ArgsView(self.0);
        if let ArgNode::List(items) = self.0.node(idx)? {
            return items
                .iter()
                .map(|&child| args.unpack_unless_selector(child, context, budget))
                .collect();
        }
        Ok(vec![args.unpack_unless_selector(idx, context, budget)?])
    }

    /// Build top-level `query(match, unless = None, suppress = None)` via strict two-phase preflight + materialization.
    fn invoke_query(self, budget: DslByteBudget) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(3_usize), val_const::CTX_QUERY)?;
        args.reject_unknown_kwargs(
            &[
                val_const::KW_MATCH,
                val_const::KW_UNLESS,
                val_const::KW_SUPPRESS,
            ],
            val_const::CTX_QUERY,
        )?;
        let match_idx =
            args.require_arg(ArgIndex(0_usize), val_const::KW_MATCH, val_const::CTX_QUERY)?;
        let unless_lookup = args.get_arg(
            ArgIndex(1_usize),
            val_const::KW_UNLESS,
            val_const::CTX_QUERY,
        )?;
        let suppress_lookup = args.get_arg(
            ArgIndex(2_usize),
            val_const::KW_SUPPRESS,
            val_const::CTX_QUERY,
        )?;
        let mut pre = self.preflight_match_arms(match_idx, val_const::KW_MATCH, budget)?;
        let unless_idx = match unless_lookup {
            ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None) => {
                pre = self.preflight_unless_selectors(idx, val_const::KW_UNLESS, pre, budget)?;
                ArgLookup::Present(idx)
            }
            ArgLookup::Present(_) | ArgLookup::Absent => ArgLookup::Absent,
        };
        let suppress_idx = match suppress_lookup {
            ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None) => {
                let RyoData::Suppress(spec) = args.unpack_ryo(idx, val_const::KW_SUPPRESS)? else {
                    return Err(FaultView(StarAttr(val_const::ERR_SUPPRESS_ARG)).into_error());
                };
                let suppress_bytes = SuppressionView(spec.as_ref()).payload_bytes().0;
                let next_bytes = pre.bytes.0.saturating_add(suppress_bytes);
                if next_bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                pre.bytes = TickCount(next_bytes);
                ArgLookup::Present(idx)
            }
            ArgLookup::Present(_) | ArgLookup::Absent => ArgLookup::Absent,
        };
        let arms = self.materialize_match_arms(match_idx, val_const::KW_MATCH)?;
        let mut builder = Query::all(arms);
        if let ArgLookup::Present(idx) = unless_idx {
            for excl in self.materialize_unless_selectors(idx, val_const::KW_UNLESS, budget)? {
                builder = builder.unless(excl);
            }
        }
        if let ArgLookup::Present(idx) = suppress_idx {
            let RyoData::Suppress(spec) = args.unpack_ryo(idx, val_const::KW_SUPPRESS)? else {
                return Err(FaultView(StarAttr(val_const::ERR_SUPPRESS_ARG)).into_error());
            };
            builder = SuppressionView(spec.as_ref()).apply_query(builder);
        }
        Ok(RyoData::Query(QueryHandle::from(MaterializedQuery {
            query: builder,
            estimated_bytes: TickCount(pre.bytes.0.max(128_usize)),
        })))
    }

    /// Build one of the 5 value modifiers (`not_`, `gt`, `ge`, `lt`, `le`) within `budget`.
    fn invoke_modifier(self, op: ModifierOp, budget: DslByteBudget) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(1_usize), val_const::CTX_MODIFIER)?;
        args.check_no_kwargs(val_const::CTX_MODIFIER)?;
        let val_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_VALUE,
            val_const::CTX_MODIFIER,
        )?;
        if let ArgNode::Ryo(RyoData::Expr(expr)) = self.0.node(val_idx)?
            && expr
                .payload_bytes
                .0
                .max(expr.nodes.0.saturating_mul(64_usize))
                > budget.0
        {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let payload = args.unpack_modifier_payload(val_idx, op, budget)?;
        if ModifierPayloadView(&payload).payload_bytes().0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(RyoData::Modifier(op, Box::new(payload)))
    }

    /// Resolve the borrowed `BranchStarterPlan` for a branch starter (`after_same`/`before_same` defer key binding).
    fn resolve_branch_starter_plan(
        self,
        nav_kind: NavMethodKind,
        var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<BranchStarterPlan<'a>, DslError> {
        match nav_kind {
            NavMethodKind::AfterSame | NavMethodKind::BeforeSame => {
                let args = ArgsView(self.0);
                let (ctx, axis) = if nav_kind == NavMethodKind::AfterSame {
                    (val_const::CTX_AFTER_SAME, NavAxisPlan::After)
                } else {
                    (val_const::CTX_BEFORE_SAME, NavAxisPlan::Before)
                };
                let prop_idx = args.require_arg(ArgIndex(0_usize), val_const::KW_PROP, ctx)?;
                let prop = VocabView(args.unpack_str(prop_idx, ctx)?).parse_fact_property()?;
                Ok(BranchStarterPlan {
                    axis,
                    root_key: StarBranchKey::SameProp(prop),
                    kind_pos: ArgIndex(1_usize),
                    require_kind: NavKindReq::Optional,
                    reserved: ReservedKwargs::PropKindThroughOutside,
                })
            }
            NavMethodKind::Field
            | NavMethodKind::Parent
            | NavMethodKind::Prev
            | NavMethodKind::Next
            | NavMethodKind::Prior
            | NavMethodKind::Leading
            | NavMethodKind::Declaration
            | NavMethodKind::Shadowed
            | NavMethodKind::After
            | NavMethodKind::Before
            | NavMethodKind::Child
            | NavMethodKind::Contains
            | NavMethodKind::Ancestor
            | NavMethodKind::Nearest => {
                let NavVerbPlan {
                    axis,
                    kind_pos,
                    require_kind,
                    reserved,
                    ..
                } = OpsNavView(self.0).resolve_nav_verb_plan(nav_kind, var, var, budget)?;
                Ok(BranchStarterPlan {
                    axis,
                    root_key: StarBranchKey::Auto,
                    kind_pos,
                    require_kind,
                    reserved,
                })
            }
        }
    }

    /// Build any of the 16 branch starter functions via two-phase zero-alloc preflight before SDK construction.
    fn invoke_branch_starter(
        self,
        nav_kind: NavMethodKind,
        var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let base_step = constants::STEP_HANDLE_BYTES;
        if base_step > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let rem_after_seed = DslByteBudget(budget.0.saturating_sub(base_step));
        let args = ArgsView(self.0);
        let plan = self.resolve_branch_starter_plan(nav_kind, var, rem_after_seed)?;
        let axis_bytes = NavAxisPlanView(plan.axis).axis_bytes();
        args.check_max_pos(
            ArgIndex(plan.kind_pos.0.saturating_add(1_usize)),
            val_const::CTX_BRANCH,
        )?;
        let kind_arg = args.get_arg(plan.kind_pos, val_const::KW_KIND, val_const::CTX_BRANCH)?;
        OpsNavView(self.0).preflight_nav_args(
            NavPreflightCtx {
                axis_bytes,
                stage: StarStage::Ast,
                existing_conds: TickCount(0_usize),
                kind_arg,
                require_kind: plan.require_kind,
                reserved: plan.reserved,
            },
            budget,
        )?;
        let axis = NavAxisPlanView(plan.axis).into_owned();
        let kw = KwargRoleView(plan.reserved);
        let through_arg = if kw.classify(val_const::KW_THROUGH) == KwargRole::Reserved {
            self.0.named_at(val_const::KW_THROUGH)
        } else {
            ArgLookup::Absent
        };
        let outside_arg = if kw.classify(val_const::KW_OUTSIDE) == KwargRole::Reserved {
            self.0.named_at(val_const::KW_OUTSIDE)
        } else {
            ArgLookup::Absent
        };
        let kind_budget = DslByteBudget(rem_after_seed.0.saturating_sub(axis_bytes.0));
        let (kinds, kind_bytes) = match kind_arg {
            ArgLookup::Present(idx) => {
                if matches!(self.0.node(idx)?, ArgNode::None) {
                    (Kinds::wildcard(), TickCount(0_usize))
                } else {
                    let parsed = args.parse_kind_selection(idx, kind_budget)?;
                    (parsed.kinds, parsed.payload_bytes)
                }
            }
            ArgLookup::Absent => (Kinds::wildcard(), TickCount(0_usize)),
        };
        let path_budget = DslByteBudget(kind_budget.0.saturating_sub(kind_bytes.0));
        let path =
            PathArgsView(self.0).parse_edge_path_kwargs(through_arg, outside_arg, path_budget)?;
        let pred_budget = DslByteBudget(path_budget.0.saturating_sub(path.payload_bytes().0));
        let preds = PredArgsView(self.0).parse_inline_preds(plan.reserved, pred_budget)?;
        let compiled = PredApplyView(StarStage::Ast).compile_inline_preds(var, preds)?;
        let pred_view = PredBytesView(&compiled);
        let pred_bytes = pred_view.bytes();
        let pred_conds = BudgetView(TickCount(0_usize))
            .add_within_limit(pred_view.cond_count(), LowerLimitKind::Conds)?;
        let seed_bytes = TickCount(
            pred_bytes
                .0
                .saturating_add(kind_bytes.0)
                .saturating_add(axis_bytes.0)
                .saturating_add(path.payload_bytes().0)
                .saturating_add(constants::STEP_HANDLE_BYTES),
        );
        if seed_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let target = StarSelector {
            step: StepHandle::from(SelectorStep::Seed(SelectorSeed::Ast {
                kinds,
                var,
                preds: compiled,
            })),
            stage: StarStage::Ast,
            cursor_var: var,
            primary_var: var,
            node_count: TickCount(1_usize),
            cond_count: pred_conds,
            field_count: TickCount(0_usize),
            payload_bytes: seed_bytes,
            step_bytes: seed_bytes,
        };
        Ok(RyoData::from(StarBranch {
            meta: BranchMetaHandle::from(StarBranchMeta { axis, path }),
            seal: BranchSealKind::Default,
            root_key: plan.root_key,
            target,
            root_var: var,
        }))
    }

    /// Build simple 1-arg unary scalar transforms (`char_len`, `lower`, `natural_key`, file-order) within `budget`.
    fn invoke_simple_unary_scalar(
        self,
        op: SimpleUnaryScalar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_no_kwargs(val_const::CTX_SCALAR_XFORM)?;
        let ctx = match op {
            SimpleUnaryScalar::CharLen => val_const::CTX_CHAR_LEN,
            SimpleUnaryScalar::Lower => val_const::CTX_LOWER,
            SimpleUnaryScalar::NaturalKey => val_const::CTX_NATURAL_KEY,
            SimpleUnaryScalar::FirstInFile => val_const::CTX_FIRST_IN_FILE,
            SimpleUnaryScalar::PrevInFile => val_const::CTX_PREV_IN_FILE,
            SimpleUnaryScalar::PriorCountInFile => val_const::CTX_PRIOR_COUNT_IN_FILE,
            SimpleUnaryScalar::CountInFile => val_const::CTX_COUNT_IN_FILE,
        };
        args.check_max_pos(ArgIndex(1_usize), ctx)?;
        let idx = args.require_arg(ArgIndex(0_usize), val_const::KW_EXPR, ctx)?;
        let val = args.unpack_expr_val(idx, budget)?;
        let built = ExprOpsView(budget).apply_simple_unary(val, op)?;
        Ok(RyoData::from(built))
    }

    /// Build text+pattern unary transforms (`count_matches`, `distinct_matches`, `strip_prefix`, `strip_suffix`) within `budget`.
    fn invoke_pattern_scalar(
        self,
        op: PatternScalar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_no_kwargs(val_const::CTX_SCALAR_XFORM)?;
        let (ctx, second_kw) = match op {
            PatternScalar::CountMatches => (val_const::CTX_COUNT_MATCHES, val_const::KW_PATTERN),
            PatternScalar::DistinctMatches => {
                (val_const::CTX_DISTINCT_MATCHES, val_const::KW_PATTERN)
            }
            PatternScalar::StripPrefix => (val_const::CTX_STRIP_PREFIX, val_const::KW_PREFIX),
            PatternScalar::StripSuffix => (val_const::CTX_STRIP_SUFFIX, val_const::KW_SUFFIX),
        };
        args.check_max_pos(ArgIndex(2_usize), ctx)?;
        let expr_idx = args.require_arg(ArgIndex(0_usize), val_const::KW_EXPR, ctx)?;
        let text_idx = args.require_arg(ArgIndex(1_usize), second_kw, ctx)?;
        let lit = args.unpack_str(text_idx, ctx)?;
        let inner_cap = DslByteBudget(budget.0.saturating_sub(lit.0.len()));
        let val = args.unpack_expr_val(expr_idx, inner_cap)?;
        let built = ExprOpsView(budget).apply_pattern_unary(val, op, lit)?;
        Ok(RyoData::from(built))
    }

    /// Build span-measure, variadic, and count scalar globals within `budget`.
    fn invoke_multi_scalar(
        self,
        op: MultiScalar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_no_kwargs(val_const::CTX_SCALAR_XFORM)?;
        let built = match op {
            MultiScalar::Between => {
                args.check_max_pos(ArgIndex(2_usize), val_const::CTX_BETWEEN)?;
                let first = args.require_arg(
                    ArgIndex(0_usize),
                    val_const::KW_FIRST,
                    val_const::CTX_BETWEEN,
                )?;
                let second = args.require_arg(
                    ArgIndex(1_usize),
                    val_const::KW_SECOND,
                    val_const::CTX_BETWEEN,
                )?;
                let lhs = args.unpack_var_id(first, val_const::CTX_BETWEEN)?;
                let rhs = args.unpack_var_id(second, val_const::CTX_BETWEEN)?;
                ExprVal::from(Expr::between(lhs, rhs))
            }
            MultiScalar::LeadingGap | MultiScalar::TrailingGap => {
                let ctx = if op == MultiScalar::LeadingGap {
                    val_const::CTX_LEADING_GAP
                } else {
                    val_const::CTX_TRAILING_GAP
                };
                args.check_max_pos(ArgIndex(1_usize), ctx)?;
                let var_idx = args.require_arg(ArgIndex(0_usize), val_const::KW_VAR, ctx)?;
                let var = args.unpack_var_id(var_idx, ctx)?;
                let expr = if op == MultiScalar::LeadingGap {
                    Expr::leading_gap(var)
                } else {
                    Expr::trailing_gap(var)
                };
                ExprVal::from(expr)
            }
            MultiScalar::Concat => {
                let Some((&first_idx, rest)) = self.0.pos.split_first() else {
                    return Err(FaultView(StarAttr(val_const::ERR_CONCAT_MIN_TWO)).into_error());
                };
                if rest.is_empty() {
                    return Err(FaultView(StarAttr(val_const::ERR_CONCAT_MIN_TWO)).into_error());
                }
                let init = args.unpack_expr_val(first_idx, budget)?;
                rest.iter().try_fold(init, |acc, &next_idx| {
                    let rem = DslByteBudget(budget.0.saturating_sub(acc.payload_bytes.0));
                    let rhs = args.unpack_expr_val(next_idx, rem)?;
                    ExprOpsView(budget).combine_binary(acc, rhs, BinaryExprOp::Concat)
                })?
            }
            MultiScalar::Tuple => self.build_tuple_scalar(budget)?,
            MultiScalar::AncestorCount | MultiScalar::ChildCount => {
                let ctx = if op == MultiScalar::AncestorCount {
                    val_const::CTX_ANCESTOR_COUNT
                } else {
                    val_const::CTX_CHILD_COUNT
                };
                args.check_max_pos(ArgIndex(2_usize), ctx)?;
                let var = args.unpack_var_id(
                    args.require_arg(ArgIndex(0_usize), val_const::KW_VAR, ctx)?,
                    ctx,
                )?;
                let kinds = args.unpack_str_or_list(
                    args.require_arg(ArgIndex(1_usize), val_const::KW_KINDS, ctx)?,
                    ctx,
                    budget,
                )?;
                let kind_bytes = kinds.iter().fold(64_usize, |acc, item| {
                    acc.saturating_add(item.0.len()).saturating_add(24_usize)
                });
                if kind_bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let expr = if op == MultiScalar::AncestorCount {
                    Expr::ancestor_count(var, kinds.iter().map(AsRef::as_ref))
                } else {
                    Expr::child_count(var, kinds.iter().map(AsRef::as_ref))
                };
                ExprVal {
                    expr,
                    origin: ExprOrigin::Compound,
                    nodes: TickCount(1_usize),
                    depth: ArenaDepth(0_usize),
                    payload_bytes: TickCount(kind_bytes),
                }
            }
        };
        Ok(RyoData::from(built))
    }

    /// Pre-check byte footprint and build a `tuple_(...)` scalar expression within `budget`.
    fn build_tuple_scalar(self, budget: DslByteBudget) -> Result<ExprVal, DslError> {
        let args = ArgsView(self.0);
        if self.0.pos.len() < 2_usize {
            return Err(FaultView(StarAttr(val_const::ERR_TUPLE_MIN_TWO)).into_error());
        }
        let est_bytes = self.0.pos.iter().try_fold(64_usize, |acc, &idx| {
            let rem = DslByteBudget(budget.0.saturating_sub(acc));
            let next = acc.saturating_add(args.estimate_arg_bytes(idx, rem)?.0);
            if next > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            Ok(next)
        })?;
        if est_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let mut total_bytes = 64_usize;
        let mut items: Vec<ExprVal> = Vec::with_capacity(self.0.pos.len());
        for &idx in &self.0.pos {
            let rem = DslByteBudget(budget.0.saturating_sub(total_bytes));
            let item = args.unpack_expr_val(idx, rem)?;
            total_bytes = total_bytes.saturating_add(item.payload_bytes.0);
            if total_bytes > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            items.push(item);
        }
        TupleExprView(budget).build_tuple(items)
    }

    /// Unpack a `RyoData::Series` `SeriesVal` within `budget` before cloning.
    fn unpack_series(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<SeriesVal, DslError> {
        match ArgsView(self.0).unpack_ryo(idx, context)? {
            RyoData::Series(val) => {
                if val.payload_bytes.0 > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(val.as_ref().clone())
            }
            RyoData::Select
            | RyoData::Lang(_)
            | RyoData::Glob(_)
            | RyoData::Selector(_)
            | RyoData::Cross(_)
            | RyoData::Branch(_)
            | RyoData::Reachable(_)
            | RyoData::PropRef(..)
            | RyoData::Expr(_)
            | RyoData::Modifier(..)
            | RyoData::Cond(_)
            | RyoData::Query(_)
            | RyoData::Suppress(_)
            | RyoData::FlowStepOp(_)
            | RyoData::FlowSelector(_)
            | RyoData::Callable(_) => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_SERIES)))
            }
        }
    }

    /// Build window series and aggregate helpers within `budget`.
    fn invoke_series_helper(
        self,
        op: SeriesGlobal,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_no_kwargs(val_const::KW_SERIES)?;
        match op {
            SeriesGlobal::Start => {
                args.check_max_pos(ArgIndex(1_usize), val_const::CTX_SERIES_START)?;
                let idx = args.require_arg(
                    ArgIndex(0_usize),
                    val_const::KW_VAR,
                    val_const::CTX_SERIES_START,
                )?;
                let var = args.unpack_var_id(idx, val_const::CTX_SERIES_START)?;
                Ok(RyoData::from(SeriesVal::from(WindowSeries::start(var))))
            }
            SeriesGlobal::Col => {
                args.check_max_pos(ArgIndex(2_usize), val_const::CTX_SERIES_COL)?;
                let var_idx = args.require_arg(
                    ArgIndex(0_usize),
                    val_const::KW_VAR,
                    val_const::CTX_SERIES_COL,
                )?;
                let prop_idx = args.require_arg(
                    ArgIndex(1_usize),
                    val_const::KW_PROP,
                    val_const::CTX_SERIES_COL,
                )?;
                let prop = VocabView(args.unpack_str(prop_idx, val_const::CTX_SERIES_COL)?)
                    .parse_syntax_property()?;
                let var = args.unpack_var_id(var_idx, val_const::CTX_SERIES_COL)?;
                Ok(RyoData::from(SeriesVal::from(WindowSeries::column(
                    var, prop,
                ))))
            }
            SeriesGlobal::Value => {
                args.check_max_pos(ArgIndex(1_usize), val_const::CTX_SERIES_VALUE)?;
                let idx = args.require_arg(
                    ArgIndex(0_usize),
                    val_const::KW_EXPR,
                    val_const::CTX_SERIES_VALUE,
                )?;
                let val = args.unpack_expr_val(idx, budget)?;
                Ok(RyoData::from(ExprOpsView(budget).lift_series_value(val)?))
            }
            SeriesGlobal::Diff | SeriesGlobal::PriorMax => {
                let (ctx, first_kw, second_kw, bin_op) = if op == SeriesGlobal::Diff {
                    (
                        val_const::CTX_SERIES_DIFF,
                        val_const::KW_LHS,
                        val_const::KW_RHS,
                        BinarySeriesOp::Difference,
                    )
                } else {
                    (
                        val_const::CTX_SERIES_PRIOR_MAX,
                        val_const::KW_ORDER,
                        val_const::KW_VALUES,
                        BinarySeriesOp::PriorMax,
                    )
                };
                args.check_max_pos(ArgIndex(2_usize), ctx)?;
                let lhs_idx = args.require_arg(ArgIndex(0_usize), first_kw, ctx)?;
                let rhs_idx = args.require_arg(ArgIndex(1_usize), second_kw, ctx)?;
                let lhs = self.unpack_series(lhs_idx, ctx, budget)?;
                let rem = DslByteBudget(budget.0.saturating_sub(lhs.payload_bytes.0));
                let rhs = self.unpack_series(rhs_idx, ctx, rem)?;
                Ok(RyoData::from(
                    ExprOpsView(budget).combine_series(lhs, rhs, bin_op)?,
                ))
            }
            SeriesGlobal::Maximum | SeriesGlobal::DistinctCount => {
                let (ctx, agg_op) = if op == SeriesGlobal::Maximum {
                    (val_const::CTX_MAXIMUM, SeriesAggOp::Maximum)
                } else {
                    (val_const::CTX_DISTINCT_COUNT, SeriesAggOp::DistinctCount)
                };
                args.check_max_pos(ArgIndex(1_usize), ctx)?;
                let idx = args.require_arg(ArgIndex(0_usize), val_const::KW_SERIES, ctx)?;
                let series = self.unpack_series(idx, ctx, budget)?;
                Ok(RyoData::from(
                    ExprOpsView(budget).aggregate_series(series, agg_op)?,
                ))
            }
        }
    }
}
