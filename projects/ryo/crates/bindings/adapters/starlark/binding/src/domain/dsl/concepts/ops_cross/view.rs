//! Pure borrowed view executing zero-SQL cross-file verbs (`.has`/`.no` with `on`, `.count(by = ...)`, `.reachable(...).count(...)`).

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::view::ArgsView;
use super::super::ir_call::types::{
    ArgIdx, ArgLookup, ArgNode, CallInput, RyoData, SelectorMethod,
};
use super::super::ir_call::view::KeyExprEstimateView;
use super::super::ir_handle::types::{SelectorFootprint, StarCross, StarReachable};
use super::super::ir_ids::types::{ArgIndex, StarAttr, TickCount};
use super::super::ir_ops::types::LowerLimitKind;
use super::super::ir_ops::view::{BudgetView, ExprOpsView, FaultView, SuppressionView};
use super::super::materialize::view::{GlobCostView, MaterializeView, SelectorCostView};
use super::super::pred_args::types::{ParsedByKeys, ParsedKeyPair, ParsedKeySide, ParsedMatchKeys};
use super::super::pred_args::view::PredArgsView;
use super::super::value_text::constants as val_const;
use super::super::vocab::view::VocabView;
use super::types::{
    ByListPreflight, CountMode, CrossLeftSource, CrossMatchKind, DistinctKey, HasNoMode,
};
use ryo::query::select::{
    CountSelector, CrossSelector, KeyPair, MatchKey, MatchKeySide, NodeVar, PropRef, Selector,
};

/// Pure borrowed view preflighting and unpacking cross-file `on = ...`, `by = ...`, and endpoint keys.
#[derive(Clone, Copy)]
pub(crate) struct CrossKeyArgsView<'a>(pub(crate) &'a CallInput<'a>);

impl CrossKeyArgsView<'_> {
    /// Parse one grouping/key item from a property name string or scalar expression with exact byte footprint.
    pub(crate) fn parse_key_side(
        self,
        idx: ArgIdx,
        default_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<ParsedKeySide, DslError> {
        if let ArgNode::Text(prop_name) = self.0.node(idx)? {
            let prop = VocabView(StarAttr(prop_name.as_ref())).parse_fact_property()?;
            return Ok(ParsedKeySide {
                side: MatchKeySide::prop(PropRef::of(default_var, prop)),
                payload_bytes: TickCount(64_usize),
            });
        }
        let val = ArgsView(self.0).unpack_expr_val(idx, budget)?;
        let bytes = val.payload_bytes.0.max(64_usize);
        if bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(ParsedKeySide {
            side: ExprOpsView(budget).into_match_key_side(val)?,
            payload_bytes: TickCount(bytes),
        })
    }

    /// Zero-allocation Phase-1 preflight over one grouping/key side (`Text` prop name or expression).
    pub(crate) fn preflight_key_side(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let bytes = if let ArgNode::Text(prop_name) = self.0.node(idx)? {
            VocabView(StarAttr(prop_name.as_ref())).check_fact_property()?;
            64_usize
        } else {
            KeyExprEstimateView(self.0)
                .estimate_expr(idx, budget)?
                .0
                .max(64_usize)
        };
        if bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(TickCount(bytes))
    }

    /// Zero-allocation Phase-1 preflight over a `by = [...]` grouping key list returning backing and total bytes.
    fn preflight_by_key_list(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<ByListPreflight, DslError> {
        if items.is_empty() {
            return Err(FaultView(StarAttr(val_const::ERR_BY_NON_EMPTY)).into_error());
        }
        let vec_backing = items
            .len()
            .next_power_of_two()
            .max(4_usize)
            .saturating_mul(constants::MATERIALIZED_MATCH_KEY_SIDE_BYTES);
        if vec_backing > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let est_view = KeyExprEstimateView(self.0);
        let mut pre_extra = 0_usize;
        for &child in items {
            let rem = DslByteBudget(
                budget
                    .0
                    .saturating_sub(vec_backing)
                    .saturating_sub(pre_extra),
            );
            let extra = if let ArgNode::Text(prop_name) = self.0.node(child)? {
                VocabView(StarAttr(prop_name.as_ref())).check_fact_property()?;
                0_usize
            } else {
                est_view.estimate_expr(child, rem)?.0
            };
            pre_extra = pre_extra.saturating_add(extra);
            if vec_backing.saturating_add(pre_extra) > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(ByListPreflight {
            vec_backing: TickCount(vec_backing),
            total_bytes: TickCount(vec_backing.saturating_add(pre_extra)),
        })
    }

    /// Zero-allocation Phase-1 preflight over a complete `by = ...` argument BEFORE materializing.
    fn preflight_by_keys(
        self,
        by_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        match self.0.node(by_idx)? {
            ArgNode::List(items) | ArgNode::Tuple(items) => Ok(self
                .preflight_by_key_list(items.as_slice(), budget)?
                .total_bytes),
            ArgNode::Text(_) | ArgNode::Ryo(_) => self.preflight_key_side(by_idx, budget),
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_) => {
                Err(FaultView(StarAttr(val_const::ERR_BY_NON_EMPTY)).into_error())
            }
        }
    }

    /// Parse `by = ...` grouping keys via strict two-phase preflight before `Vec::with_capacity`.
    pub(crate) fn parse_by_keys(
        self,
        by_idx: ArgIdx,
        cursor_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<ParsedByKeys, DslError> {
        match self.0.node(by_idx)? {
            ArgNode::List(items) | ArgNode::Tuple(items) => {
                let vec_backing = self
                    .preflight_by_key_list(items.as_slice(), budget)?
                    .vec_backing
                    .0;
                let mut keys = Vec::with_capacity(items.len());
                let mut extra_spent = 0_usize;
                for &child in items {
                    let rem = DslByteBudget(
                        budget
                            .0
                            .saturating_sub(vec_backing)
                            .saturating_sub(extra_spent),
                    );
                    let parsed = self.parse_key_side(child, cursor_var, rem)?;
                    let extra = if matches!(self.0.node(child)?, ArgNode::Text(_)) {
                        0_usize
                    } else {
                        parsed.payload_bytes.0
                    };
                    extra_spent = extra_spent.saturating_add(extra);
                    if vec_backing.saturating_add(extra_spent) > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    keys.push(parsed.side);
                }
                Ok(ParsedByKeys {
                    keys,
                    payload_bytes: TickCount(vec_backing.saturating_add(extra_spent)),
                })
            }
            ArgNode::Text(_) | ArgNode::Ryo(_) => {
                let parsed = self.parse_key_side(by_idx, cursor_var, budget)?;
                Ok(ParsedByKeys {
                    keys: vec![parsed.side],
                    payload_bytes: parsed.payload_bytes,
                })
            }
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_) => {
                Err(FaultView(StarAttr(val_const::ERR_BY_NON_EMPTY)).into_error())
            }
        }
    }

    /// Parse a 2-element `(left_expr, right_expr)` tuple via two-phase preflight of BOTH sides BEFORE materializing.
    fn parse_key_pair_tuple(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<ParsedKeyPair, DslError> {
        let [left_idx, right_idx] = items else {
            return Err(FaultView(StarAttr(val_const::ERR_JOIN_PAIR_TUPLE)).into_error());
        };
        let est_view = KeyExprEstimateView(self.0);
        let left_est = est_view.estimate_expr(*left_idx, budget)?.0;
        let right_rem = DslByteBudget(budget.0.saturating_sub(left_est));
        let right_est = est_view.estimate_expr(*right_idx, right_rem)?.0;
        if left_est.saturating_add(right_est) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        let left_val = args.unpack_expr_val(*left_idx, budget)?;
        let rem = DslByteBudget(budget.0.saturating_sub(left_val.payload_bytes.0));
        let right_val = args.unpack_expr_val(*right_idx, rem)?;
        let bytes = left_val
            .payload_bytes
            .0
            .saturating_add(right_val.payload_bytes.0)
            .max(64_usize);
        if bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(ParsedKeyPair {
            pair: KeyPair::of(
                ExprOpsView(budget).into_match_key_side(left_val)?,
                ExprOpsView(budget).into_match_key_side(right_val)?,
            ),
            payload_bytes: TickCount(bytes),
        })
    }

    /// Zero-allocation Phase-1 preflight over a multi-key `on = [...]` list BEFORE `Vec::with_capacity`.
    fn preflight_match_key_list(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        if items.is_empty() {
            return Err(FaultView(StarAttr(val_const::ERR_ON_LIST_NON_EMPTY)).into_error());
        }
        let vec_backing = items
            .len()
            .next_power_of_two()
            .max(4_usize)
            .saturating_mul(constants::MATERIALIZED_KEY_PAIR_BYTES);
        if vec_backing > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let est_view = KeyExprEstimateView(self.0);
        let mut pre_extra = 0_usize;
        for &entry in items {
            let rem = DslByteBudget(
                budget
                    .0
                    .saturating_sub(vec_backing)
                    .saturating_sub(pre_extra),
            );
            let extra = if let ArgNode::Text(prop_name) = self.0.node(entry)? {
                VocabView(StarAttr(prop_name.as_ref())).check_fact_property()?;
                0_usize
            } else if let ArgNode::Tuple(tuple_items) = self.0.node(entry)? {
                let [left_idx, right_idx] = tuple_items.as_slice() else {
                    return Err(FaultView(StarAttr(val_const::ERR_JOIN_PAIR_TUPLE)).into_error());
                };
                let left_est = est_view.estimate_expr(*left_idx, rem)?.0;
                let right_rem = DslByteBudget(rem.0.saturating_sub(left_est));
                let right_est = est_view.estimate_expr(*right_idx, right_rem)?.0;
                left_est.saturating_add(right_est)
            } else {
                return Err(FaultView(StarAttr(val_const::ERR_ON_LIST_ENTRY)).into_error());
            };
            pre_extra = pre_extra.saturating_add(extra);
            if vec_backing.saturating_add(pre_extra) > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(TickCount(vec_backing))
    }

    /// Parse cross-file `on = ...` keys via strict two-phase preflight before `Vec::with_capacity`.
    pub(crate) fn parse_match_keys(
        self,
        on_idx: ArgIdx,
        left_var: NodeVar,
        right_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<ParsedMatchKeys, DslError> {
        match self.0.node(on_idx)? {
            ArgNode::Text(prop_name) => {
                let prop = VocabView(StarAttr(prop_name.as_ref())).parse_fact_property()?;
                Ok(ParsedMatchKeys {
                    key: MatchKey::pair(PropRef::of(left_var, prop), PropRef::of(right_var, prop)),
                    payload_bytes: TickCount(constants::MATERIALIZED_KEY_PAIR_BYTES),
                })
            }
            ArgNode::Tuple(items) => {
                let parsed = self.parse_key_pair_tuple(items.as_slice(), budget)?;
                let key = match (parsed.pair.left, parsed.pair.right) {
                    (MatchKeySide::Prop(left), MatchKeySide::Prop(right)) => {
                        MatchKey::pair(left, right)
                    }
                    (left, right) => MatchKey::sides(left, right),
                };
                Ok(ParsedMatchKeys {
                    key,
                    payload_bytes: TickCount(
                        parsed
                            .payload_bytes
                            .0
                            .max(constants::MATERIALIZED_KEY_PAIR_BYTES),
                    ),
                })
            }
            ArgNode::List(items) => {
                let vec_backing = self.preflight_match_key_list(items.as_slice(), budget)?.0;
                let mut pairs = Vec::with_capacity(items.len());
                let mut extra_spent = 0_usize;
                for &entry in items {
                    let rem = DslByteBudget(
                        budget
                            .0
                            .saturating_sub(vec_backing)
                            .saturating_sub(extra_spent),
                    );
                    let (pair, extra) = if let ArgNode::Text(prop_name) = self.0.node(entry)? {
                        let prop = VocabView(StarAttr(prop_name.as_ref())).parse_fact_property()?;
                        (
                            KeyPair::of(PropRef::of(left_var, prop), PropRef::of(right_var, prop)),
                            0_usize,
                        )
                    } else if let ArgNode::Tuple(tuple_items) = self.0.node(entry)? {
                        let parsed = self.parse_key_pair_tuple(tuple_items.as_slice(), rem)?;
                        (parsed.pair, parsed.payload_bytes.0)
                    } else {
                        return Err(FaultView(StarAttr(val_const::ERR_ON_LIST_ENTRY)).into_error());
                    };
                    extra_spent = extra_spent.saturating_add(extra);
                    if vec_backing.saturating_add(extra_spent) > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    pairs.push(pair);
                }
                Ok(ParsedMatchKeys {
                    key: MatchKey::many(pairs),
                    payload_bytes: TickCount(vec_backing.saturating_add(extra_spent)),
                })
            }
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => Err(FaultView(StarAttr(val_const::ERR_ON_ARG)).into_error()),
        }
    }
}

/// Pure `Copy` view inspecting and materializing a preflighted [`CrossLeftSource`].
#[derive(Clone, Copy)]
struct CrossLeftView<'a>(CrossLeftSource<'a>);

impl CrossLeftView<'_> {
    /// Return complete materialized [`SelectorFootprint`] for `self.0` without materializing.
    fn footprint(self) -> SelectorFootprint {
        match self.0 {
            CrossLeftSource::Selector(sel) => SelectorCostView(sel).footprint(),
            CrossLeftSource::Glob(glob) => GlobCostView(glob).footprint(),
        }
    }

    /// Return the cursor variable of `self.0`.
    const fn cursor_var(self) -> NodeVar {
        match self.0 {
            CrossLeftSource::Selector(sel) => sel.cursor_var,
            CrossLeftSource::Glob(glob) => glob.cursor_var,
        }
    }

    /// Materialize `self.0` into a canonical [`Selector`] after whole-call preflight passes.
    fn materialize(self) -> Result<Selector, DslError> {
        match self.0 {
            CrossLeftSource::Selector(sel) => MaterializeView(sel).materialize(),
            CrossLeftSource::Glob(glob) => Ok(glob.materialize_selector()),
        }
    }
}

/// Pure borrowed view executing zero-SQL cross-file query composition from `CallInput`.
#[derive(Clone, Copy)]
pub(crate) struct OpsCrossView<'a>(pub(crate) &'a CallInput<'a>);

impl OpsCrossView<'_> {
    /// Classify whether `.has(...)` / `.no(...)` targets cross-file matching or single-file/directory use.
    pub(crate) fn classify_has_no_mode(self) -> HasNoMode {
        if matches!(self.0.named_at(val_const::KW_ON), ArgLookup::Present(_)) {
            return HasNoMode::CrossFile;
        }
        if let Some(&first_idx) = self.0.pos.first()
            && let Ok(ArgNode::Ryo(data)) = self.0.node(first_idx)
            && matches!(*data, RyoData::Selector(_) | RyoData::Glob(_))
        {
            return HasNoMode::CrossFile;
        }
        HasNoMode::SingleOrDir
    }

    /// Classify whether `.count(...)` targets repo-wide grouping (`by = ...`) or single-file edge counting.
    pub(crate) fn classify_count_mode(self) -> CountMode {
        if matches!(self.0.named_at(val_const::KW_BY), ArgLookup::Present(_))
            || matches!(
                self.0.named_at(val_const::KW_DISTINCT),
                ArgLookup::Present(_)
            )
        {
            return CountMode::RepoBy;
        }
        CountMode::SingleBranch
    }

    /// Build cross-file `.has(other, on = ...)` or `.no(other, on = ...)` via `CrossSelector` AFTER full preflight.
    pub(crate) fn invoke_cross_match(
        self,
        left: CrossLeftSource<'_>,
        kind: CrossMatchKind,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        let (ctx, missing_on_err) = match kind {
            CrossMatchKind::Matching => (
                val_const::CTX_CROSS_HAS,
                val_const::ERR_CROSS_HAS_REQUIRES_ON,
            ),
            CrossMatchKind::Without => {
                (val_const::CTX_CROSS_NO, val_const::ERR_CROSS_NO_REQUIRES_ON)
            }
        };
        args.check_max_pos(ArgIndex(1_usize), ctx)?;
        args.reject_unknown_kwargs(&[val_const::KW_OTHER, val_const::KW_ON], ctx)?;
        let other_idx = args.require_arg(ArgIndex(0_usize), val_const::KW_OTHER, ctx)?;
        let ArgLookup::Present(on_idx) = self.0.named_at(val_const::KW_ON) else {
            return Err(FaultView(StarAttr(missing_on_err)).into_error());
        };
        let left_view = CrossLeftView(left);
        let left_fp = left_view.footprint();
        let left_var = left_view.cursor_var();
        let left_base = left_fp
            .bytes
            .0
            .saturating_add(constants::MATERIALIZED_CROSS_OVERHEAD);
        if left_base > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let right_cap = DslByteBudget(budget.0.saturating_sub(left_base));
        let right = args.unpack_single_selector(other_idx, ctx, right_cap)?;
        let right_fp = SelectorCostView(&right).footprint();
        let base_bytes = left_base.saturating_add(right_fp.bytes.0);
        if base_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let nodes =
            BudgetView(left_fp.nodes).add_within_limit(right_fp.nodes, LowerLimitKind::Nodes)?;
        let conds =
            BudgetView(left_fp.conds).add_within_limit(right_fp.conds, LowerLimitKind::Conds)?;
        let fields =
            BudgetView(left_fp.fields).add_within_limit(right_fp.fields, LowerLimitKind::Fields)?;
        let on_budget = DslByteBudget(budget.0.saturating_sub(base_bytes));
        let parsed_on = CrossKeyArgsView(self.0).parse_match_keys(
            on_idx,
            left_var,
            right.cursor_var,
            on_budget,
        )?;
        let total_bytes = base_bytes.saturating_add(parsed_on.payload_bytes.0);
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let left_sel = left_view.materialize()?;
        let right_sel = MaterializeView(&right).materialize()?;
        let cross = match kind {
            CrossMatchKind::Matching => CrossSelector::matching(left_sel, right_sel, parsed_on.key),
            CrossMatchKind::Without => CrossSelector::without(left_sel, right_sel, parsed_on.key),
        };
        Ok(RyoData::from(StarCross::Cross {
            selector: Box::new(cross),
            cursor_var: left_var,
            cross_field_count: TickCount(0_usize),
            cross_field_backing: TickCount(0_usize),
            footprint: SelectorFootprint {
                nodes,
                conds,
                fields,
                bytes: TickCount(total_bytes),
            },
        }))
    }

    /// Build repo-wide `.count(pred, by = ..., distinct = ...)` directly via `CountSelector` AFTER full preflight.
    pub(crate) fn invoke_count_by(
        self,
        source: CrossLeftSource<'_>,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        let pred_args = PredArgsView(self.0);
        args.check_max_pos(ArgIndex(1_usize), val_const::CTX_COUNT_BY)?;
        args.reject_unknown_kwargs(
            &[
                val_const::KW_THRESHOLD,
                val_const::KW_BY,
                val_const::KW_DISTINCT,
            ],
            val_const::CTX_COUNT_BY,
        )?;
        let pred_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_THRESHOLD,
            val_const::CTX_COUNT_BY,
        )?;
        let ArgLookup::Present(by_idx) = self.0.named_at(val_const::KW_BY) else {
            return Err(FaultView(StarAttr(val_const::ERR_BY_NON_EMPTY)).into_error());
        };
        let pred = pred_args.parse_count_pred(pred_idx)?;
        let src_view = CrossLeftView(source);
        let src_fp = src_view.footprint();
        let cursor_var = src_view.cursor_var();
        let base_bytes = src_fp
            .bytes
            .0
            .saturating_add(constants::MATERIALIZED_COUNT_OVERHEAD);
        if base_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let key_args = CrossKeyArgsView(self.0);
        let key_budget = DslByteBudget(budget.0.saturating_sub(base_bytes));
        let pre_by = key_args.preflight_by_keys(by_idx, key_budget)?.0;
        let dist_arg = if let ArgLookup::Present(dist_idx) = self.0.named_at(val_const::KW_DISTINCT)
            && !matches!(self.0.node(dist_idx)?, ArgNode::None)
        {
            let pre_dist_rem = DslByteBudget(key_budget.0.saturating_sub(pre_by));
            let pre_dist = key_args.preflight_key_side(dist_idx, pre_dist_rem)?.0;
            if pre_by.saturating_add(pre_dist) > key_budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            ArgLookup::Present(dist_idx)
        } else {
            ArgLookup::Absent
        };
        let parsed_by = key_args.parse_by_keys(by_idx, cursor_var, key_budget)?;
        let mut total_bytes = base_bytes.saturating_add(parsed_by.payload_bytes.0);
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let parsed_dist = if let ArgLookup::Present(dist_idx) = dist_arg {
            let dist_budget = DslByteBudget(budget.0.saturating_sub(total_bytes));
            let parsed = key_args.parse_key_side(dist_idx, cursor_var, dist_budget)?;
            total_bytes = total_bytes.saturating_add(parsed.payload_bytes.0);
            if total_bytes > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            DistinctKey::Present(parsed.side)
        } else {
            DistinctKey::Absent
        };
        let source_sel = src_view.materialize()?;
        let mut count = CountSelector::count_by_many(source_sel, parsed_by.keys, pred);
        if let DistinctKey::Present(side) = parsed_dist {
            count = count.distinct(side);
        }
        Ok(RyoData::from(StarCross::Count {
            selector: Box::new(count),
            cursor_var,
            cross_field_count: TickCount(0_usize),
            cross_field_backing: TickCount(0_usize),
            footprint: SelectorFootprint {
                nodes: src_fp.nodes,
                conds: src_fp.conds,
                fields: src_fp.fields,
                bytes: TickCount(total_bytes),
            },
        }))
    }

    /// Build `.reachable(from_ = ..., to = ...).count(pred)` directly via `CrossSelector::reachable_count`.
    pub(crate) fn invoke_reachable_count(
        self,
        reach: &StarReachable,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let total_bytes = reach
            .footprint
            .bytes
            .0
            .saturating_add(constants::MATERIALIZED_CROSS_OVERHEAD);
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(1_usize), val_const::CTX_REACHABLE_COUNT)?;
        args.reject_unknown_kwargs(&[val_const::KW_THRESHOLD], val_const::CTX_REACHABLE_COUNT)?;
        let pred_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_THRESHOLD,
            val_const::CTX_REACHABLE_COUNT,
        )?;
        let pred = PredArgsView(self.0).parse_count_pred(pred_idx)?;
        let cross = CrossSelector::reachable_count(
            reach.edges.clone(),
            reach.from.clone(),
            reach.to.clone(),
            pred,
        );
        Ok(RyoData::from(StarCross::Cross {
            selector: Box::new(cross),
            cursor_var: reach.cursor_var,
            cross_field_count: TickCount(0_usize),
            cross_field_backing: TickCount(0_usize),
            footprint: SelectorFootprint {
                nodes: reach.footprint.nodes,
                conds: reach.footprint.conds,
                fields: reach.footprint.fields,
                bytes: TickCount(total_bytes),
            },
        }))
    }

    /// Apply `.suppress(spec)` onto a cross-file `StarCross` within `budget`.
    fn invoke_cross_suppress(
        self,
        cross: &StarCross,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let base_fp = cross.footprint();
        if base_fp.bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let rem = DslByteBudget(budget.0.saturating_sub(base_fp.bytes.0));
        let policy = ArgsView(self.0).unpack_suppress_arg(rem)?;
        let view = SuppressionView(&policy);
        let total_bytes = base_fp.bytes.0.saturating_add(view.payload_bytes().0);
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let footprint = SelectorFootprint {
            bytes: TickCount(total_bytes),
            ..base_fp
        };
        let next = match cross.clone() {
            StarCross::Count {
                selector,
                cursor_var,
                cross_field_count,
                cross_field_backing,
                ..
            } => StarCross::Count {
                selector: Box::new(view.apply_count(*selector)),
                cursor_var,
                cross_field_count,
                cross_field_backing,
                footprint,
            },
            StarCross::Cross {
                selector,
                cursor_var,
                cross_field_count,
                cross_field_backing,
                ..
            } => StarCross::Cross {
                selector: Box::new(view.apply_cross(*selector)),
                cursor_var,
                cross_field_count,
                cross_field_backing,
                footprint,
            },
        };
        Ok(RyoData::from(next))
    }

    /// Execute a method bound on a cross-file `StarCross` (`CountSelector` or `CrossSelector`) within `budget`.
    pub(crate) fn invoke_cross(
        self,
        cross: &StarCross,
        method: SelectorMethod,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        match method {
            SelectorMethod::WithFields => {
                let base_fp = cross.footprint();
                let (old_own, old_backing) = match cross {
                    StarCross::Count {
                        cross_field_count,
                        cross_field_backing,
                        ..
                    }
                    | StarCross::Cross {
                        cross_field_count,
                        cross_field_backing,
                        ..
                    } => (cross_field_count.0, cross_field_backing.0),
                };
                let added_len = self.0.named.len();
                let next_fields = BudgetView(base_fp.fields)
                    .add_within_limit(TickCount(added_len), LowerLimitKind::Fields)?;
                let new_own = old_own.saturating_add(added_len);
                let new_backing_slots = if new_own == 0_usize {
                    0_usize
                } else if old_own == 0_usize {
                    added_len.next_power_of_two().max(4_usize)
                } else {
                    new_own.saturating_mul(2_usize).max(4_usize)
                };
                let new_backing =
                    new_backing_slots.saturating_mul(constants::MATERIALIZED_FIELD_BYTES);
                let backing_delta = new_backing.saturating_sub(old_backing);
                let live_base = base_fp.bytes.0.saturating_add(new_backing);
                if live_base > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let rem = DslByteBudget(budget.0.saturating_sub(live_base));
                let added = PredArgsView(self.0).parse_payload_fields(base_fp.fields, rem)?;
                let added_entry_bytes = added.iter().fold(0_usize, |acc, field| {
                    acc.saturating_add(field.payload_bytes.0)
                });
                if live_base.saturating_add(added_entry_bytes) > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let total_bytes = base_fp
                    .bytes
                    .0
                    .saturating_add(backing_delta)
                    .saturating_add(added_entry_bytes);
                let footprint = SelectorFootprint {
                    fields: next_fields,
                    bytes: TickCount(total_bytes),
                    ..base_fp
                };
                let next = match cross.clone() {
                    StarCross::Count {
                        selector,
                        cursor_var,
                        ..
                    } => {
                        let updated = added.into_iter().fold(*selector, |acc, field| {
                            acc.with_field(field.name.0.as_ref(), field.value)
                        });
                        StarCross::Count {
                            selector: Box::new(updated),
                            cursor_var,
                            cross_field_count: TickCount(new_own),
                            cross_field_backing: TickCount(new_backing),
                            footprint,
                        }
                    }
                    StarCross::Cross {
                        selector,
                        cursor_var,
                        ..
                    } => {
                        let updated = added.into_iter().fold(*selector, |acc, field| {
                            acc.with_field(field.name.0.as_ref(), field.value)
                        });
                        StarCross::Cross {
                            selector: Box::new(updated),
                            cursor_var,
                            cross_field_count: TickCount(new_own),
                            cross_field_backing: TickCount(new_backing),
                            footprint,
                        }
                    }
                };
                Ok(RyoData::from(next))
            }
            SelectorMethod::Suppress => self.invoke_cross_suppress(cross, budget),
            SelectorMethod::Nav(_)
            | SelectorMethod::Boundary(_)
            | SelectorMethod::Emit(_)
            | SelectorMethod::Has
            | SelectorMethod::No
            | SelectorMethod::Count
            | SelectorMethod::FlowVoid
            | SelectorMethod::Cycles
            | SelectorMethod::Reachable => {
                Err(FaultView(StarAttr(val_const::ERR_CHAIN_ON_CROSS)).into_error())
            }
        }
    }
}
