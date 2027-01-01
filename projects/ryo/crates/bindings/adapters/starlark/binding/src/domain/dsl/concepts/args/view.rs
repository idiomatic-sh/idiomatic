//! Pure borrowed `CallInput` argument unpacker view producing canonical `ryo::query::select` inputs.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgLookup, ArgNode, CallInput, RyoData, VarLookup};
use super::super::ir_call::view::{ArgWalkView, KeyExprEstimateView};
use super::super::ir_expr::types::{ExprOrigin, ExprVal, ModifierOp, ModifierPayload};
use super::super::ir_handle::types::{
    BranchHandle, SelectorFootprint, SelectorSeed, SelectorStep, StarBranch, StarCross, StarGlob,
    StarSelector, StarSuppression, StepHandle,
};
use super::super::ir_ids::types::{ArenaDepth, ArgIndex, StarAttr, StarInt, StarText, TickCount};
use super::super::ir_ops::view::{FaultView, NodeVarView, SuppressionView, TupleExprView};
use super::super::materialize::view::{GlobCostView, MaterializeView, SelectorCostView};
use super::super::value_text::constants as val_const;
use super::super::vocab::types::AttrProp;
use super::types::{KwargRole, ParsedKinds, ReservedKwargs};
use ryo::query::select::{Arm, Expr, Kinds, NodeVar, Selector};

/// Pure borrowed view classifying keyword arguments against a reserved-parameter set.
#[derive(Clone, Copy)]
pub(crate) struct KwargRoleView(pub(crate) ReservedKwargs);

impl KwargRoleView {
    /// Classify whether `key` is reserved under `self.0`.
    pub(crate) fn classify(self, key: StarAttr<'_>) -> KwargRole {
        let matched = match self.0 {
            ReservedKwargs::None => false,
            ReservedKwargs::Kind => key == val_const::KW_KIND,
            ReservedKwargs::KindThrough => {
                key == val_const::KW_KIND || key == val_const::KW_THROUGH
            }
            ReservedKwargs::NameKindThrough => {
                key == val_const::KW_NAME
                    || key == val_const::KW_KIND
                    || key == val_const::KW_THROUGH
            }
            ReservedKwargs::KindOutside => {
                key == val_const::KW_KIND || key == val_const::KW_OUTSIDE
            }
            ReservedKwargs::KindThroughOutside => {
                key == val_const::KW_KIND
                    || key == val_const::KW_THROUGH
                    || key == val_const::KW_OUTSIDE
            }
            ReservedKwargs::LineScope => {
                key == val_const::KW_OUTSIDE || key == val_const::KW_INSIDE
            }
            ReservedKwargs::PropKindThroughOutside => {
                key == val_const::KW_PROP
                    || key == val_const::KW_KIND
                    || key == val_const::KW_THROUGH
                    || key == val_const::KW_OUTSIDE
            }
        };
        if matched {
            KwargRole::Reserved
        } else {
            KwargRole::Predicate
        }
    }
}

/// Pure borrowed view projecting a `RyoData` into a scalar `ExprVal`.
#[derive(Clone, Copy)]
pub(crate) struct RyoExprView<'a>(pub(crate) &'a RyoData);

impl RyoExprView<'_> {
    /// Convert `self.0` into a scalar `ExprVal` within `budget` before cloning any existing `Expr`.
    pub(crate) fn to_expr_val(self, budget: DslByteBudget) -> Result<ExprVal, DslError> {
        match self.0 {
            RyoData::PropRef(pref) => match pref.prop {
                AttrProp::Fact(prop) => Ok(NodeVarView(pref.var).read_expr(prop)),
                AttrProp::Bound(_) => {
                    Err(FaultView(StarAttr(val_const::ERR_BOUND_ONLY_SPAN)).into_error())
                }
            },
            RyoData::Expr(val) => {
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
            | RyoData::Modifier(..)
            | RyoData::Series(_)
            | RyoData::Cond(_)
            | RyoData::Query(_)
            | RyoData::Suppress(_)
            | RyoData::FlowStepOp(_)
            | RyoData::FlowSelector(_)
            | RyoData::Callable(_) => {
                Err(FaultView(StarAttr(val_const::ERR_EXPECTED_PROP_OR_EXPR)).into_error())
            }
        }
    }
}

/// Pure borrowed view unpacking flat `CallInput` arguments into typed SDK inputs.
#[derive(Clone, Copy)]
pub(crate) struct ArgsView<'a>(pub(crate) &'a CallInput<'a>);

impl<'a> ArgsView<'a> {
    /// Return `Ok(())` when `self.0` has no unexpected positional arguments past `max_pos`.
    pub(crate) fn check_max_pos(
        self,
        max_pos: ArgIndex,
        context: StarAttr<'_>,
    ) -> Result<(), DslError> {
        if self.0.pos.len() > max_pos.0 {
            return Err(FaultView(context).with_detail(StarAttr(val_const::ERR_TOO_MANY_POS)));
        }
        Ok(())
    }

    /// Return `Ok(())` when `self.0` carries no keyword arguments.
    pub(crate) fn check_no_kwargs(self, context: StarAttr<'_>) -> Result<(), DslError> {
        if !self.0.named.is_empty() {
            return Err(FaultView(context).with_detail(StarAttr(val_const::ERR_UNEXPECTED_KWARGS)));
        }
        Ok(())
    }

    /// Reject any keyword argument whose name is not listed in `allowed`.
    pub(crate) fn reject_unknown_kwargs(
        self,
        allowed: &[StarAttr<'_>],
        context: StarAttr<'_>,
    ) -> Result<(), DslError> {
        let all_allowed =
            match *allowed {
                [] => self.0.named.is_empty(),
                [first] => self.0.named.iter().all(|entry| entry.name == first),
                [first, second] => self
                    .0
                    .named
                    .iter()
                    .all(|entry| entry.name == first || entry.name == second),
                [first, second, third] => self.0.named.iter().all(|entry| {
                    entry.name == first || entry.name == second || entry.name == third
                }),
                [..] => {
                    let mut sorted: Vec<&str> = allowed.iter().map(|kw| kw.0).collect();
                    sorted.sort_unstable();
                    self.0
                        .named
                        .iter()
                        .all(|entry| sorted.binary_search(&entry.name.0).is_ok())
                }
            };
        if !all_allowed {
            return Err(FaultView(context).with_detail(StarAttr(val_const::ERR_UNEXPECTED_KWARGS)));
        }
        Ok(())
    }

    /// Look up an argument that may be passed positionally at `pos_idx` or by keyword `name`.
    pub(crate) fn get_arg(
        self,
        pos_idx: ArgIndex,
        name: StarAttr<'_>,
        context: StarAttr<'_>,
    ) -> Result<ArgLookup, DslError> {
        let from_pos = self.0.pos_at(pos_idx);
        let from_kw = self.0.named_at(name);
        match (from_pos, from_kw) {
            (ArgLookup::Present(_), ArgLookup::Present(_)) => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_DUPLICATE_ARG)))
            }
            (ArgLookup::Present(idx), ArgLookup::Absent)
            | (ArgLookup::Absent, ArgLookup::Present(idx)) => Ok(ArgLookup::Present(idx)),
            (ArgLookup::Absent, ArgLookup::Absent) => Ok(ArgLookup::Absent),
        }
    }

    /// Require an argument passed positionally at `pos_idx` or by keyword `name`.
    pub(crate) fn require_arg(
        self,
        pos_idx: ArgIndex,
        name: StarAttr<'_>,
        context: StarAttr<'_>,
    ) -> Result<ArgIdx, DslError> {
        match self.get_arg(pos_idx, name, context)? {
            ArgLookup::Present(idx) => Ok(idx),
            ArgLookup::Absent => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_MISSING_ARG)))
            }
        }
    }

    /// Unpack a required string argument as `StarAttr`.
    pub(crate) fn unpack_str(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<StarAttr<'a>, DslError> {
        match self.0.node(idx)? {
            ArgNode::Text(text) => Ok(StarAttr(text.as_ref())),
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::List(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_STR)))
            }
        }
    }

    /// Unpack a single string or non-empty list/tuple of strings within `budget` before allocating.
    pub(crate) fn unpack_str_or_list(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<Vec<StarText>, DslError> {
        let est = self.estimate_arg_bytes(idx, budget)?;
        if est.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        match self.0.node(idx)? {
            ArgNode::Text(text) => Ok(vec![StarText(Box::from(text.as_ref()))]),
            ArgNode::List(items) | ArgNode::Tuple(items) => {
                if items.is_empty() {
                    return Err(
                        FaultView(context).with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY))
                    );
                }
                items
                    .iter()
                    .map(|&child| Ok(StarText(Box::from(self.unpack_str(child, context)?.0))))
                    .collect()
            }
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST)))
            }
        }
    }

    /// Unpack a signed 64-bit integer.
    pub(crate) fn unpack_i64(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<StarInt, DslError> {
        match self.0.node(idx)? {
            ArgNode::Int(num) => Ok(*num),
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Text(_)
            | ArgNode::List(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_INT)))
            }
        }
    }

    /// Unpack a non-negative integer count as [`TickCount`].
    pub(crate) fn unpack_repeat_count(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<TickCount, DslError> {
        let raw = self.unpack_i64(idx, context)?;
        let Ok(val) = usize::try_from(raw.0) else {
            return Err(
                FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_NON_NEG_INT))
            );
        };
        Ok(TickCount(val))
    }

    /// Unpack a `RyoData` reference from `self.0`.
    pub(crate) fn unpack_ryo(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<&'a RyoData, DslError> {
        match self.0.node(idx)? {
            ArgNode::Ryo(data) => Ok(*data),
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Text(_)
            | ArgNode::List(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_) => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_RYO_VAL)))
            }
        }
    }

    /// Unpack a `NodeVar` from a `Glob`, `Selector`, `Cross`, `Reachable`, or `Branch` handle.
    pub(crate) fn unpack_var_id(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<NodeVar, DslError> {
        let data = self.unpack_ryo(idx, context)?;
        match data.cursor_var_lookup() {
            VarLookup::Found(var) => Ok(var),
            VarLookup::NotHandle => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_HANDLE)))
            }
        }
    }

    /// Unpack a single-file `StarSelector` from a `Glob` or `Selector` within `budget` before cloning.
    pub(crate) fn unpack_single_selector(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        match self.unpack_ryo(idx, context)? {
            RyoData::Selector(sel) => Ok(sel.as_ref().clone()),
            RyoData::Glob(glob) => {
                let glob_step = constants::STEP_HANDLE_BYTES.saturating_add(size_of::<StarGlob>());
                let seed_bytes = glob.payload_bytes.0.saturating_add(glob_step);
                if seed_bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(StarSelector {
                    step: StepHandle::from(SelectorStep::Seed(SelectorSeed::Glob(Box::new(
                        glob.as_ref().clone(),
                    )))),
                    stage: glob.stage,
                    cursor_var: glob.cursor_var,
                    primary_var: glob.cursor_var,
                    node_count: TickCount(1_usize),
                    cond_count: TickCount(0_usize),
                    field_count: glob.field_count,
                    payload_bytes: TickCount(seed_bytes),
                    step_bytes: TickCount(glob_step),
                })
            }
            RyoData::Cross(_) | RyoData::Reachable(_) => {
                Err(FaultView(context)
                    .with_detail(StarAttr(val_const::ERR_EXPECTED_SINGLE_SELECTOR)))
            }
            RyoData::Select
            | RyoData::Lang(_)
            | RyoData::Branch(_)
            | RyoData::PropRef(..)
            | RyoData::Expr(_)
            | RyoData::Modifier(..)
            | RyoData::Series(_)
            | RyoData::Cond(_)
            | RyoData::Query(_)
            | RyoData::Suppress(_)
            | RyoData::FlowStepOp(_)
            | RyoData::FlowSelector(_)
            | RyoData::Callable(_) => {
                Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_SELECTOR)))
            }
        }
    }

    /// Estimate the complete materialized byte, node, cond, and field footprint of a positive `Arm` BEFORE materializing.
    pub(crate) fn estimate_query_arm(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<SelectorFootprint, DslError> {
        let data = self.unpack_ryo(idx, context)?;
        if let RyoData::Glob(glob) = data {
            Ok(GlobCostView(glob).footprint())
        } else if let RyoData::Selector(sel) = data {
            Ok(SelectorCostView(sel).footprint())
        } else if let RyoData::Cross(cross) = data {
            let fp = cross.footprint();
            Ok(SelectorFootprint {
                nodes: fp.nodes,
                conds: fp.conds,
                fields: fp.fields,
                bytes: TickCount(
                    fp.bytes
                        .0
                        .saturating_add(constants::MATERIALIZED_ARM_SLOT_BYTES),
                ),
            })
        } else {
            Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_SELECTOR)))
        }
    }

    /// Estimate the complete materialized byte, node, cond, and field footprint of an `unless` selector BEFORE materializing.
    pub(crate) fn estimate_unless_selector(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<SelectorFootprint, DslError> {
        if matches!(
            self.unpack_ryo(idx, context)?,
            RyoData::Cross(_) | RyoData::Reachable(_)
        ) {
            return Err(
                FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_SINGLE_SELECTOR))
            );
        }
        self.estimate_query_arm(idx, context)
    }

    /// Unpack any positive `Arm` (`Glob`, `Selector`, or `Cross`).
    pub(crate) fn unpack_query_arm(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<Arm, DslError> {
        let data = self.unpack_ryo(idx, context)?;
        if let RyoData::Glob(glob) = data {
            Ok(Arm::from(glob.materialize_selector()))
        } else if let RyoData::Selector(sel) = data {
            Ok(Arm::from(MaterializeView(sel.as_ref()).materialize()?))
        } else if let RyoData::Cross(cross) = data {
            match cross.as_ref() {
                StarCross::Count { selector, .. } => Ok(Arm::from(selector.as_ref().clone())),
                StarCross::Cross { selector, .. } => Ok(Arm::from(selector.as_ref().clone())),
            }
        } else {
            Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_SELECTOR)))
        }
    }

    /// Unpack a single-file `Selector` for `unless = ...` within `budget`.
    pub(crate) fn unpack_unless_selector(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<Selector, DslError> {
        let sel = self.unpack_single_selector(idx, context, budget)?;
        MaterializeView(&sel).materialize()
    }

    /// Unpack a shared `BranchHandle` reference (O(1) clone).
    pub(crate) fn unpack_branch_handle(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<BranchHandle, DslError> {
        if let RyoData::Branch(branch) = self.unpack_ryo(idx, context)? {
            Ok(branch.clone())
        } else {
            Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_BRANCH)))
        }
    }

    /// Unpack a `StarBranch` reference.
    pub(crate) fn unpack_branch(
        self,
        idx: ArgIdx,
        context: StarAttr<'_>,
    ) -> Result<&'a StarBranch, DslError> {
        if let RyoData::Branch(branch) = self.unpack_ryo(idx, context)? {
            Ok(branch.as_ref())
        } else {
            Err(FaultView(context).with_detail(StarAttr(val_const::ERR_EXPECTED_BRANCH)))
        }
    }

    /// Parse a [`Kinds`] filter and its byte footprint from `"*"`, string, list, or `not_(...)` within `budget`.
    pub(crate) fn parse_kind_selection(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<ParsedKinds, DslError> {
        let est = self.estimate_arg_bytes(idx, budget)?;
        match self.0.node(idx)? {
            ArgNode::Text(text) => {
                let text_ref = text.as_ref();
                if text_ref == val_const::KW_WILDCARD {
                    Ok(ParsedKinds {
                        kinds: Kinds::wildcard(),
                        payload_bytes: TickCount(0_usize),
                    })
                } else {
                    Ok(ParsedKinds {
                        kinds: Kinds::one(text_ref),
                        payload_bytes: TickCount(text_ref.len().saturating_add(64_usize)),
                    })
                }
            }
            ArgNode::Ryo(data) => {
                let RyoData::Modifier(op, payload) = *data else {
                    return Err(FaultView(StarAttr(val_const::ERR_KIND_ARG)).into_error());
                };
                if *op != ModifierOp::Not {
                    return Err(FaultView(StarAttr(val_const::ERR_KIND_MODIFIER)).into_error());
                }
                match payload.as_ref() {
                    ModifierPayload::Text(single) => Ok(ParsedKinds {
                        kinds: Kinds::not_(single.as_ref()),
                        payload_bytes: TickCount(single.0.len().saturating_add(64_usize)),
                    }),
                    ModifierPayload::TextList(items) => {
                        let bytes = items.iter().fold(64_usize, |acc, item| {
                            acc.saturating_add(item.0.len()).saturating_add(24_usize)
                        });
                        if bytes > budget.0 {
                            return Err(
                                FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                            );
                        }
                        Ok(ParsedKinds {
                            kinds: Kinds::not_any(items.iter().map(AsRef::as_ref)),
                            payload_bytes: TickCount(bytes),
                        })
                    }
                    ModifierPayload::TupleSet(_)
                    | ModifierPayload::Number(_)
                    | ModifierPayload::Expr(_) => {
                        Err(FaultView(StarAttr(val_const::ERR_KIND_NOT_STR)).into_error())
                    }
                }
            }
            ArgNode::List(_) | ArgNode::Tuple(_) => {
                let items = self.unpack_str_or_list(idx, val_const::KW_KIND, budget)?;
                let bytes = items
                    .iter()
                    .fold(64_usize, |acc, item| {
                        acc.saturating_add(item.0.len()).saturating_add(24_usize)
                    })
                    .max(est.0);
                if bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(ParsedKinds {
                    kinds: Kinds::any_of(items.iter().map(AsRef::as_ref)),
                    payload_bytes: TickCount(bytes),
                })
            }
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_) => Err(FaultView(StarAttr(val_const::ERR_KIND_ARG)).into_error()),
        }
    }

    /// Unpack a non-tuple scalar argument into a budgeted `ExprVal` within `budget`.
    fn unpack_scalar_expr_atom(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<ExprVal, DslError> {
        match self.0.node(idx)? {
            ArgNode::Ryo(data) => RyoExprView(data).to_expr_val(budget),
            ArgNode::Text(text) => {
                let bytes = text.as_ref().len().saturating_add(64_usize);
                if bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(ExprVal {
                    expr: Expr::text(text.as_ref()),
                    origin: ExprOrigin::Compound,
                    nodes: TickCount(1_usize),
                    depth: ArenaDepth(0_usize),
                    payload_bytes: TickCount(bytes),
                })
            }
            ArgNode::BoolTrue => Ok(ExprVal::from(Expr::num(1_i64))),
            ArgNode::BoolFalse => Ok(ExprVal::from(Expr::num(0_i64))),
            ArgNode::Int(num) => Ok(ExprVal::from(Expr::num(num.0))),
            ArgNode::List(items) => {
                let est = KeyExprEstimateView(self.0).estimate_expr(idx, budget)?;
                if est.0 > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                self.unpack_list_as_expr(items.as_slice(), budget)
            }
            ArgNode::None | ArgNode::Tuple(_) | ArgNode::Dict(_) => {
                Err(FaultView(StarAttr(val_const::ERR_EXPECTED_EXPR_ARG)).into_error())
            }
        }
    }

    /// Estimate the owned native byte footprint of any borrowed `ArgNode` (including `Dict`) within `cap` with zero heap allocation.
    pub(crate) fn estimate_arg_bytes(
        self,
        root_idx: ArgIdx,
        cap: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        ArgWalkView(self.0).estimate_bytes(root_idx, cap)
    }

    /// Unpack a call argument into a budgeted `ExprVal` within `budget` before cloning.
    pub(crate) fn unpack_expr_val(
        self,
        root_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<ExprVal, DslError> {
        let ArgNode::Tuple(items) = self.0.node(root_idx)? else {
            return self.unpack_scalar_expr_atom(root_idx, budget);
        };
        let est = KeyExprEstimateView(self.0).estimate_expr(root_idx, budget)?;
        if est.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let mut spent = 64_usize;
        let elems = items
            .iter()
            .map(|&child| {
                let rem = DslByteBudget(budget.0.saturating_sub(spent));
                let elem = self.unpack_scalar_expr_atom(child, rem)?;
                spent = spent.saturating_add(elem.payload_bytes.0);
                if spent > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(elem)
            })
            .collect::<Result<Vec<ExprVal>, DslError>>()?;
        TupleExprView(budget).build_tuple(elems)
    }

    /// Unpack a list into `Expr::text_set` or `Expr::tuple_set` within `budget`.
    fn unpack_list_as_expr(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<ExprVal, DslError> {
        let Some(&first) = items.first() else {
            return Err(FaultView(StarAttr(val_const::ERR_EXPR_LIST_NON_EMPTY)).into_error());
        };
        if matches!(self.0.node(first)?, ArgNode::Text(_)) {
            let strings = items
                .iter()
                .map(|&child| {
                    self.unpack_str(child, val_const::CTX_TEXT_SET)
                        .map(|attr| attr.0)
                })
                .collect::<Result<Vec<&str>, DslError>>()?;
            let bytes = strings.iter().fold(64_usize, |acc, text| {
                acc.saturating_add(text.len()).saturating_add(24_usize)
            });
            if bytes > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            return Ok(ExprVal {
                expr: Expr::text_set(strings),
                origin: ExprOrigin::Compound,
                nodes: TickCount(1_usize),
                depth: ArenaDepth(0_usize),
                payload_bytes: TickCount(bytes),
            });
        }
        let mut spent = 64_usize;
        let rows = items
            .iter()
            .map(|&row| {
                let rem = DslByteBudget(budget.0.saturating_sub(spent));
                let unpacked = self.unpack_str_or_list(row, val_const::CTX_TUPLE_SET, rem)?;
                spent = unpacked
                    .iter()
                    .fold(spent.saturating_add(24_usize), |acc, text| {
                        acc.saturating_add(text.0.len()).saturating_add(24_usize)
                    });
                if spent > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(unpacked)
            })
            .collect::<Result<Vec<Vec<StarText>>, DslError>>()?;
        Ok(ExprVal {
            expr: Expr::tuple_set(rows.iter().map(|row| row.iter().map(AsRef::as_ref))),
            origin: ExprOrigin::Compound,
            nodes: TickCount(1_usize),
            depth: ArenaDepth(0_usize),
            payload_bytes: TickCount(spent),
        })
    }

    /// Unpack a `ModifierPayload` for `not_`, `gt`, `ge`, `lt`, or `le` within `budget`.
    pub(crate) fn unpack_modifier_payload(
        self,
        idx: ArgIdx,
        op: ModifierOp,
        budget: DslByteBudget,
    ) -> Result<ModifierPayload, DslError> {
        if self.estimate_arg_bytes(idx, budget)?.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        match self.0.node(idx)? {
            ArgNode::Text(text) => Ok(ModifierPayload::Text(StarText(Box::from(text.0)))),
            ArgNode::BoolTrue => Ok(ModifierPayload::Number(StarInt(1_i64))),
            ArgNode::BoolFalse => Ok(ModifierPayload::Number(StarInt(0_i64))),
            ArgNode::Int(num) => Ok(ModifierPayload::Number(*num)),
            ArgNode::Ryo(data) => Ok(ModifierPayload::Expr(
                RyoExprView(data).to_expr_val(budget)?,
            )),
            ArgNode::List(items) => {
                if op != ModifierOp::Not {
                    return Err(FaultView(StarAttr(val_const::ERR_MOD_ORDERED_LIST)).into_error());
                }
                let Some(&first) = items.first() else {
                    return Err(FaultView(StarAttr(val_const::ERR_NOT_LIST_NON_EMPTY)).into_error());
                };
                if matches!(self.0.node(first)?, ArgNode::Tuple(_) | ArgNode::List(_)) {
                    let mut spent = 64_usize;
                    let rows = items
                        .iter()
                        .map(|&row| {
                            let rem = DslByteBudget(budget.0.saturating_sub(spent));
                            let unpacked =
                                self.unpack_str_or_list(row, val_const::CTX_TUPLE_SET, rem)?;
                            spent = unpacked.iter().fold(
                                spent.saturating_add(size_of::<Vec<Box<str>>>()),
                                |acc, text| {
                                    acc.saturating_add(text.0.len()).saturating_add(24_usize)
                                },
                            );
                            if spent > budget.0 {
                                return Err(
                                    FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                                );
                            }
                            Ok(unpacked)
                        })
                        .collect::<Result<Vec<Vec<StarText>>, DslError>>()?;
                    return Ok(ModifierPayload::TupleSet(rows));
                }
                let unpacked = self.unpack_str_or_list(idx, val_const::CTX_NOT, budget)?;
                Ok(ModifierPayload::TextList(unpacked))
            }
            ArgNode::None | ArgNode::Tuple(_) | ArgNode::Dict(_) => {
                Err(FaultView(StarAttr(val_const::ERR_MOD_OPERAND)).into_error())
            }
        }
    }

    /// Unpack a `.suppress(spec)` argument into a [`StarSuppression`] (`None` clears suppression) within `budget`.
    pub(crate) fn unpack_suppress_arg(
        self,
        budget: DslByteBudget,
    ) -> Result<StarSuppression, DslError> {
        self.check_max_pos(ArgIndex(1_usize), val_const::CTX_SUPPRESS)?;
        self.reject_unknown_kwargs(&[val_const::KW_SUPPRESS], val_const::CTX_SUPPRESS)?;
        let spec_idx = self.require_arg(
            ArgIndex(0_usize),
            val_const::KW_SUPPRESS,
            val_const::CTX_SUPPRESS,
        )?;
        if matches!(self.0.node(spec_idx)?, ArgNode::None) {
            return Ok(StarSuppression::None);
        }
        if let RyoData::Suppress(spec) = self.unpack_ryo(spec_idx, val_const::CTX_SUPPRESS)? {
            if SuppressionView(spec.as_ref()).payload_bytes().0 > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            Ok(spec.as_ref().clone())
        } else {
            Err(FaultView(StarAttr(val_const::ERR_SUPPRESS_ARG)).into_error())
        }
    }
}
