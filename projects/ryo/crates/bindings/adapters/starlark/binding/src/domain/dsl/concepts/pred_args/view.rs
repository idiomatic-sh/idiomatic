//! Pure borrowed view unpacking inline predicates, counts, span bounds, match keys, and scalar conditions.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::types::{KwargRole, ReservedKwargs};
use super::super::args::view::{ArgsView, KwargRoleView, RyoExprView};
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, RyoData, VarLookup};
use super::super::ir_expr::types::{
    CondVal, ExprOrigin, ExprVal, InlinePred, ModifierOp, ModifierPayload, PredKey, PredValue,
};
use super::super::ir_handle::types::{StarPayloadField, StarStage};
use super::super::ir_ids::types::{ArgIndex, StarAttr, StarText, TickCount};
use super::super::ir_ops::types::LowerLimitKind;
use super::super::ir_ops::view::{
    BudgetView, ExprOpsView, FaultView, ModifierPayloadView, ModifierView,
};
use super::super::value_tables::constants as val_tables;
use super::super::value_text::constants as val_const;
use super::super::vocab::types::{AttrProp, BoundProp, VocabLookup};
use super::super::vocab::view::VocabView;
use super::types::{AffixPredKind, ParsedInlinePred, PatternPredKind, PredPreflightCost, SpanSide};
use ryo::query::select::{CountBound, CountPred, Expr, Property, SpanPoint};

/// Pure borrowed view unpacking inline predicates, counts, bounds, and scalar conditions from `CallInput`.
#[derive(Clone, Copy)]
pub(crate) struct PredArgsView<'a>(pub(crate) &'a CallInput<'a>);

impl PredArgsView<'_> {
    /// Phase-1 zero-allocation preflight followed by Phase-2 unpacking of inline predicate kwargs within `budget`.
    pub(crate) fn preflight_and_parse_inline_preds(
        self,
        stage: StarStage,
        reserved: ReservedKwargs,
        budget: DslByteBudget,
    ) -> Result<Vec<InlinePred>, DslError> {
        let pre = PredPreflightView(self.0).preflight_inline_preds(
            stage,
            reserved,
            TickCount(0_usize),
            budget,
        )?;
        if pre.bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        self.parse_inline_preds(reserved, budget)
    }

    /// Parse all non-reserved keyword arguments of `self.0` into `Vec<InlinePred>` within cumulative `budget`.
    pub(crate) fn parse_inline_preds(
        self,
        reserved: ReservedKwargs,
        budget: DslByteBudget,
    ) -> Result<Vec<InlinePred>, DslError> {
        let kw = KwargRoleView(reserved);
        let mut spent = 0_usize;
        self.0
            .named
            .iter()
            .filter(|entry| kw.classify(StarAttr(entry.name.as_ref())) == KwargRole::Predicate)
            .map(|entry| {
                let rem = DslByteBudget(budget.0.saturating_sub(spent));
                let parsed =
                    self.parse_one_pred(StarAttr(entry.name.as_ref()), entry.value, rem)?;
                spent = spent.saturating_add(parsed.payload_bytes.0);
                if spent > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(parsed.pred)
            })
            .collect()
    }

    /// Parse one `(key_attr, value_idx)` inline predicate kwarg within remaining `budget`.
    fn parse_one_pred(
        self,
        key_attr: StarAttr<'_>,
        val_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<ParsedInlinePred, DslError> {
        let key = match val_tables::INLINE_PRED_KEYS
            .iter()
            .find(|&&(key_name, _)| key_name == key_attr.0)
        {
            Some(&(_, pred_key)) => pred_key,
            None => match VocabView(key_attr).lookup_fact_property() {
                VocabLookup::Found(prop) => PredKey::Prop(prop),
                VocabLookup::Unknown => {
                    return Err(
                        FaultView(StarAttr(val_const::ERR_UNKNOWN_PRED)).with_detail(key_attr)
                    );
                }
            },
        };
        let (value, payload_bytes) = match self.0.node(val_idx)? {
            ArgNode::Ryo(data) => {
                if let RyoData::Modifier(op, payload) = *data {
                    let bytes = ModifierPayloadView(payload.as_ref()).payload_bytes().0;
                    if bytes > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    (
                        PredValue::Modified {
                            op: *op,
                            payload: payload.as_ref().clone(),
                        },
                        TickCount(bytes),
                    )
                } else if matches!(*data, RyoData::PropRef(..) | RyoData::Expr(_)) {
                    let expr = RyoExprView(data).to_expr_val(budget)?;
                    let bytes = expr.payload_bytes;
                    (PredValue::Expr(expr), bytes)
                } else {
                    return Err(FaultView(key_attr)
                        .with_detail(StarAttr(val_const::ERR_UNSUPPORTED_RYO_PRED)));
                }
            }
            ArgNode::Text(text) => {
                let bytes = text.as_ref().len().saturating_add(64_usize);
                if bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                (
                    PredValue::Text(StarText(Box::from(text.0))),
                    TickCount(bytes),
                )
            }
            ArgNode::BoolTrue => (PredValue::FlagTrue, TickCount(64_usize)),
            ArgNode::BoolFalse => (PredValue::FlagFalse, TickCount(64_usize)),
            ArgNode::Int(num) => (PredValue::Number(*num), TickCount(64_usize)),
            ArgNode::List(_) => {
                let items = ArgsView(self.0).unpack_str_or_list(val_idx, key_attr, budget)?;
                let bytes = items.iter().fold(64_usize, |acc, item| {
                    acc.saturating_add(item.0.len()).saturating_add(24_usize)
                });
                if bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                (PredValue::TextList(items), TickCount(bytes))
            }
            ArgNode::None | ArgNode::Tuple(_) | ArgNode::Dict(_) => {
                return Err(
                    FaultView(key_attr).with_detail(StarAttr(val_const::ERR_UNSUPPORTED_PRED_VAL))
                );
            }
        };
        Ok(ParsedInlinePred {
            pred: InlinePred { key, value },
            payload_bytes,
        })
    }

    /// Parse single-file `.count(branch, threshold)` into canonical `CountBound`.
    pub(crate) fn parse_edge_count_bound(self, idx: ArgIdx) -> Result<CountBound, DslError> {
        if let ArgNode::Int(num) = self.0.node(idx)? {
            let Ok(count) = usize::try_from(num.0) else {
                return Err(FaultView(StarAttr(val_const::ERR_COUNT_NON_NEG)).into_error());
            };
            return Ok(CountBound::from(count));
        }
        let RyoData::Modifier(op, payload) =
            ArgsView(self.0).unpack_ryo(idx, val_const::CTX_COUNT)?
        else {
            return Err(FaultView(StarAttr(val_const::ERR_STAGE1_COUNT_ARG)).into_error());
        };
        let ModifierPayload::Number(raw) = payload.as_ref() else {
            return Err(FaultView(StarAttr(val_const::ERR_STAGE1_COUNT_ARG)).into_error());
        };
        match op {
            ModifierOp::Gt => {
                let Ok(count) = usize::try_from(raw.0) else {
                    return Err(FaultView(StarAttr(val_const::ERR_COUNT_GT_NON_NEG)).into_error());
                };
                Ok(CountBound::more_than(count))
            }
            ModifierOp::Ge => {
                if raw.0 <= 0_i64 {
                    return Err(FaultView(StarAttr(val_const::ERR_COUNT_GE_POS)).into_error());
                }
                let Ok(count) = usize::try_from(raw.0.saturating_sub(1_i64)) else {
                    return Err(FaultView(StarAttr(val_const::ERR_COUNT_GE_RANGE)).into_error());
                };
                Ok(CountBound::more_than(count))
            }
            ModifierOp::Lt if raw.0 == 1_i64 => Ok(CountBound::Zero),
            ModifierOp::Le if raw.0 == 0_i64 => Ok(CountBound::Zero),
            ModifierOp::Not if raw.0 == 0_i64 => Ok(CountBound::AtLeastOne),
            ModifierOp::Lt | ModifierOp::Le | ModifierOp::Not => {
                Err(FaultView(StarAttr(val_const::ERR_STAGE1_COUNT_MOD)).into_error())
            }
        }
    }

    /// Parse cross-file `.count(pred, by = ...)` or `.reachable(...).count(pred)` into canonical `CountPred`.
    pub(crate) fn parse_count_pred(self, idx: ArgIdx) -> Result<CountPred, DslError> {
        if let ArgNode::Int(num) = self.0.node(idx)? {
            let Ok(count) = usize::try_from(num.0) else {
                return Err(FaultView(StarAttr(val_const::ERR_COUNT_NON_NEG)).into_error());
            };
            return Ok(CountPred::eq(count));
        }
        let RyoData::Modifier(op, payload) =
            ArgsView(self.0).unpack_ryo(idx, val_const::CTX_COUNT)?
        else {
            return Err(FaultView(StarAttr(val_const::ERR_COUNT_PRED_ARG)).into_error());
        };
        let ModifierPayload::Number(raw) = payload.as_ref() else {
            return Err(FaultView(StarAttr(val_const::ERR_COUNT_PRED_ARG)).into_error());
        };
        let Ok(count) = usize::try_from(raw.0) else {
            return Err(FaultView(StarAttr(val_const::ERR_COUNT_NON_NEG)).into_error());
        };
        Ok(match op {
            ModifierOp::Not => CountPred::not_(count),
            ModifierOp::Gt => CountPred::gt(count),
            ModifierOp::Ge => CountPred::ge(count),
            ModifierOp::Lt => CountPred::lt(count),
            ModifierOp::Le => CountPred::le(count),
        })
    }

    /// Unpack one `.span(start, end)` endpoint directly into canonical [`SpanPoint`].
    pub(crate) fn unpack_span_bound(
        self,
        idx: ArgIdx,
        side: SpanSide,
    ) -> Result<SpanPoint, DslError> {
        let data = ArgsView(self.0).unpack_ryo(idx, val_const::CTX_SPAN)?;
        if let RyoData::PropRef(pref) = data {
            return match pref.prop {
                AttrProp::Fact(Property::Start) => Ok(SpanPoint::Start(pref.var)),
                AttrProp::Fact(Property::End) => Ok(SpanPoint::End(pref.var)),
                AttrProp::Bound(BoundProp::LineStart) => Ok(SpanPoint::LineStart(pref.var)),
                AttrProp::Bound(BoundProp::NextLine) => Ok(SpanPoint::NextLine(pref.var)),
                AttrProp::Fact(_) => {
                    Err(FaultView(StarAttr(val_const::ERR_SPAN_PROP_REF)).into_error())
                }
            };
        }
        match data.cursor_var_lookup() {
            VarLookup::Found(var) => Ok(match side {
                SpanSide::Start => SpanPoint::Start(var),
                SpanSide::End => SpanPoint::End(var),
            }),
            VarLookup::NotHandle => Err(FaultView(StarAttr(val_const::ERR_SPAN_ARG)).into_error()),
        }
    }

    /// Parse `.with_fields(**cols)` kwargs via strict two-phase preflight BEFORE `Vec::with_capacity`.
    pub(crate) fn parse_payload_fields(
        self,
        base_fields: TickCount,
        budget: DslByteBudget,
    ) -> Result<Vec<StarPayloadField>, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(0_usize), val_const::CTX_WITH_FIELDS)?;
        let total_fields = BudgetView(base_fields)
            .add_within_limit(TickCount(self.0.named.len()), LowerLimitKind::Fields)?;
        let mut pre_spent = if self.0.named.is_empty() {
            0_usize
        } else {
            self.0
                .named
                .len()
                .next_power_of_two()
                .max(4_usize)
                .saturating_mul(constants::MATERIALIZED_FIELD_BYTES)
        };
        if pre_spent > budget.0 || total_fields.0 > constants::MAX_LOWER_FIELDS {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        for entry in &self.0.named {
            let rem = DslByteBudget(budget.0.saturating_sub(pre_spent));
            let val_est = args.estimate_arg_bytes(entry.value, rem)?.0;
            pre_spent = pre_spent
                .saturating_add(entry.name.as_ref().len())
                .saturating_add(val_est)
                .saturating_add(64_usize);
            if pre_spent > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        let mut fields = Vec::with_capacity(self.0.named.len());
        let mut spent = 0_usize;
        for entry in &self.0.named {
            let rem = DslByteBudget(budget.0.saturating_sub(spent));
            let val = args.unpack_expr_val(entry.value, rem)?;
            let field_bytes = entry
                .name
                .as_ref()
                .len()
                .saturating_add(val.payload_bytes.0)
                .saturating_add(64_usize);
            spent = spent.saturating_add(field_bytes);
            if spent > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            fields.push(StarPayloadField {
                name: StarText(Box::from(entry.name.as_ref())),
                value: ExprOpsView(budget).into_payload_value(val)?,
                payload_bytes: TickCount(field_bytes),
            });
        }
        Ok(fields)
    }

    /// Build a canonical [`CondVal`] for `expr.is_(rhs_or_mod)` within `budget`.
    pub(crate) fn build_expr_is_cond(
        self,
        lhs: ExprVal,
        rhs_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<CondVal, DslError> {
        let rem = DslByteBudget(budget.0.saturating_sub(lhs.payload_bytes.0));
        if let ArgNode::Ryo(data) = self.0.node(rhs_idx)?
            && let RyoData::Modifier(op, payload) = *data
        {
            return match (op, payload.as_ref()) {
                (ModifierOp::Not, ModifierPayload::TextList(items)) => {
                    let rhs_bytes = items.iter().fold(64_usize, |acc, item| {
                        acc.saturating_add(item.0.len()).saturating_add(24_usize)
                    });
                    if rhs_bytes > rem.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(CondVal {
                        cond: lhs
                            .expr
                            .not_in(Expr::text_set(items.iter().map(AsRef::as_ref))),
                        payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
                    })
                }
                (ModifierOp::Not, ModifierPayload::TupleSet(rows)) => {
                    let rhs_bytes = ModifierPayloadView(payload.as_ref()).payload_bytes().0;
                    if rhs_bytes > rem.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(CondVal {
                        cond: lhs.expr.not_in(Expr::tuple_set(
                            rows.iter().map(|row| row.iter().map(AsRef::as_ref)),
                        )),
                        payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
                    })
                }
                (op_kind, ModifierPayload::Text(text)) => {
                    let rhs_bytes = text.0.len().saturating_add(64_usize);
                    if rhs_bytes > rem.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(CondVal {
                        cond: ModifierView(*op_kind)
                            .compare_expr(lhs.expr, Expr::text(text.as_ref())),
                        payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
                    })
                }
                (op_kind, ModifierPayload::Number(num)) => Ok(CondVal {
                    cond: ModifierView(*op_kind).compare_expr(lhs.expr, Expr::num(num.0)),
                    payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(64_usize)),
                }),
                (op_kind, ModifierPayload::Expr(val)) => {
                    let rhs_bytes = val.payload_bytes.0.saturating_add(64_usize);
                    if rhs_bytes > rem.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(CondVal {
                        cond: ModifierView(*op_kind).compare_expr(lhs.expr, val.expr.clone()),
                        payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
                    })
                }
                (_, ModifierPayload::TextList(_) | ModifierPayload::TupleSet(_)) => {
                    Err(FaultView(StarAttr(val_const::ERR_ORDERED_NO_LIST)).into_error())
                }
            };
        }
        let rhs = ArgsView(self.0).unpack_expr_val(rhs_idx, rem)?;
        let payload_bytes = TickCount(
            lhs.payload_bytes
                .0
                .saturating_add(rhs.payload_bytes.0)
                .saturating_add(64_usize),
        );
        if payload_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let cond = if matches!(self.0.node(rhs_idx)?, ArgNode::List(_)) {
            lhs.expr.is_in(rhs.expr)
        } else {
            lhs.expr.eq(rhs.expr)
        };
        Ok(CondVal {
            cond,
            payload_bytes,
        })
    }

    /// Build a canonical [`CondVal`] for literal-only `expr.matches(...)` / `expr.glob(...)` within `budget`.
    pub(crate) fn build_expr_pattern_cond(
        self,
        lhs: ExprVal,
        arg_idx: ArgIdx,
        kind: PatternPredKind,
        budget: DslByteBudget,
    ) -> Result<CondVal, DslError> {
        let rem = DslByteBudget(budget.0.saturating_sub(lhs.payload_bytes.0));
        if let ArgNode::Text(text) = self.0.node(arg_idx)? {
            let rhs_bytes = text.as_ref().len().saturating_add(64_usize);
            if rhs_bytes > rem.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            return Ok(CondVal {
                cond: match kind {
                    PatternPredKind::Regex => lhs.expr.matches(text.as_ref()),
                    PatternPredKind::Glob => lhs.expr.glob(text.as_ref()),
                },
                payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
            });
        }
        if let ArgNode::Ryo(data) = self.0.node(arg_idx)? {
            let RyoData::Modifier(op, payload) = *data else {
                return Err(FaultView(StarAttr(val_const::ERR_PATTERN_STR_OR_NOT)).into_error());
            };
            if *op != ModifierOp::Not {
                return Err(FaultView(StarAttr(val_const::ERR_PATTERN_ONLY_NOT)).into_error());
            }
            let ModifierPayload::Text(text) = payload.as_ref() else {
                return Err(FaultView(StarAttr(val_const::ERR_PATTERN_NOT_STR)).into_error());
            };
            let rhs_bytes = text.0.len().saturating_add(64_usize);
            if rhs_bytes > rem.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            return Ok(CondVal {
                cond: match kind {
                    PatternPredKind::Regex => lhs.expr.excludes(text.as_ref()),
                    PatternPredKind::Glob => lhs.expr.not_glob(text.as_ref()),
                },
                payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
            });
        }
        Err(FaultView(StarAttr(val_const::ERR_PATTERN_STR_OR_NOT)).into_error())
    }

    /// Build a canonical [`CondVal`] for `expr.starts_with(...)` / `expr.ends_with(...)` within `budget`.
    pub(crate) fn build_expr_affix_cond(
        self,
        lhs: ExprVal,
        arg_idx: ArgIdx,
        kind: AffixPredKind,
        budget: DslByteBudget,
    ) -> Result<CondVal, DslError> {
        let rem = DslByteBudget(budget.0.saturating_sub(lhs.payload_bytes.0));
        if let ArgNode::Text(text) = self.0.node(arg_idx)? {
            let rhs_bytes = text.as_ref().len().saturating_add(64_usize);
            if rhs_bytes > rem.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            let rhs = Expr::text(text.as_ref());
            return Ok(CondVal {
                cond: match kind {
                    AffixPredKind::Prefix => lhs.expr.starts_with(rhs),
                    AffixPredKind::Suffix => lhs.expr.ends_with(rhs),
                },
                payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
            });
        }
        if let ArgNode::Ryo(data) = self.0.node(arg_idx)? {
            if let RyoData::Modifier(op, payload) = *data {
                if *op != ModifierOp::Not {
                    return Err(FaultView(StarAttr(val_const::ERR_PATTERN_ONLY_NOT)).into_error());
                }
                let (rhs, rhs_bytes) = match payload.as_ref() {
                    ModifierPayload::Text(text) => {
                        let bytes = text.0.len().saturating_add(64_usize);
                        if bytes > rem.0 {
                            return Err(
                                FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                            );
                        }
                        (Expr::text(text.as_ref()), bytes)
                    }
                    ModifierPayload::Expr(val) => {
                        let bytes = val.payload_bytes.0.saturating_add(64_usize);
                        if bytes > rem.0 {
                            return Err(
                                FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                            );
                        }
                        (val.expr.clone(), bytes)
                    }
                    ModifierPayload::TextList(_)
                    | ModifierPayload::TupleSet(_)
                    | ModifierPayload::Number(_) => {
                        return Err(
                            FaultView(StarAttr(val_const::ERR_PATTERN_NOT_DYN)).into_error()
                        );
                    }
                };
                return Ok(CondVal {
                    cond: match kind {
                        AffixPredKind::Prefix => lhs.expr.not_starts_with(rhs),
                        AffixPredKind::Suffix => lhs.expr.not_ends_with(rhs),
                    },
                    payload_bytes: TickCount(lhs.payload_bytes.0.saturating_add(rhs_bytes)),
                });
            }
            if matches!(*data, RyoData::PropRef(..) | RyoData::Expr(_)) {
                let rhs_val = RyoExprView(data).to_expr_val(rem)?;
                return Ok(CondVal {
                    cond: match kind {
                        AffixPredKind::Prefix => lhs.expr.starts_with(rhs_val.expr),
                        AffixPredKind::Suffix => lhs.expr.ends_with(rhs_val.expr),
                    },
                    payload_bytes: TickCount(
                        lhs.payload_bytes
                            .0
                            .saturating_add(rhs_val.payload_bytes.0)
                            .saturating_add(64_usize),
                    ),
                });
            }
        }
        Err(FaultView(StarAttr(val_const::ERR_PATTERN_DYN_OR_NOT)).into_error())
    }
}

/// Pure borrowed zero-allocation preflight upper-bounding compiled inline predicate bytes and cond counts.
#[derive(Clone, Copy)]
pub(crate) struct PredPreflightView<'a>(pub(crate) &'a CallInput<'a>);

/// Pure borrowed zero-allocation preflight for a `RyoData` inline predicate value.
#[derive(Clone, Copy)]
struct RyoPredPreflightView<'a>(&'a RyoData);

impl RyoPredPreflightView<'_> {
    /// Estimate compiled inline-predicate bytes and exact stage-aware condition count for `self.0`.
    fn estimate_cost(
        self,
        stage: StarStage,
        key_attr: StarAttr<'_>,
        key_kind: PredKey,
    ) -> Result<PredPreflightCost, DslError> {
        let slot_size = constants::APPLIED_PRED_BYTES.max(128_usize);
        let is_affix = matches!(
            key_kind,
            PredKey::StartsWith | PredKey::EndsWith | PredKey::Matches
        );
        let joinable_key = !matches!(
            key_kind,
            PredKey::Tag | PredKey::Capture | PredKey::LineHead
        );
        let joinable_stage = matches!(stage, StarStage::Ast | StarStage::Line);
        if let RyoData::Modifier(op, payload) = self.0 {
            if is_affix
                && *op == ModifierOp::Not
                && let ModifierPayload::TextList(items) = payload.as_ref()
            {
                if items.len() > constants::MAX_LOWER_CONDS {
                    return Err(FaultView(StarAttr(constants::ERR_LOWER_NODES)).into_error());
                }
                let cond_vec = items
                    .len()
                    .next_power_of_two()
                    .max(4_usize)
                    .saturating_mul(constants::MATERIALIZED_COND_BYTES);
                let expanded = items.iter().fold(0_usize, |acc, item| {
                    acc.saturating_add(item.0.len()).saturating_add(slot_size)
                });
                let base = expanded.max(ModifierPayloadView(payload.as_ref()).payload_bytes().0);
                return Ok(PredPreflightCost {
                    bytes: TickCount(cond_vec.saturating_add(base)),
                    conds: TickCount(items.len()),
                });
            }
            let raw = ModifierPayloadView(payload.as_ref()).payload_bytes().0;
            let is_join = joinable_stage
                && joinable_key
                && matches!(
                    payload.as_ref(),
                    ModifierPayload::Expr(val) if matches!(val.origin, ExprOrigin::BareRead(_))
                );
            let is_cond = !is_join
                && match key_kind {
                    PredKey::StartsWith | PredKey::EndsWith | PredKey::Matches => {
                        *op == ModifierOp::Not
                    }
                    PredKey::Text | PredKey::Op => !matches!(
                        (*op, payload.as_ref()),
                        (
                            ModifierOp::Not,
                            ModifierPayload::Text(_) | ModifierPayload::TextList(_)
                        )
                    ),
                    PredKey::Prop(Property::Fact(_)) if stage != StarStage::Contents => {
                        matches!(payload.as_ref(), ModifierPayload::Expr(_))
                    }
                    PredKey::Line | PredKey::Prop(_) => true,
                    PredKey::Capture | PredKey::Tag | PredKey::LineHead => false,
                };
            return Ok(PredPreflightCost {
                bytes: TickCount(raw.saturating_add(slot_size)),
                conds: TickCount(usize::from(is_cond)),
            });
        }
        if matches!(self.0, RyoData::PropRef(..)) {
            let is_cond = stage == StarStage::Contents
                && matches!(key_kind, PredKey::Text | PredKey::Prop(_));
            return Ok(PredPreflightCost {
                bytes: TickCount(slot_size),
                conds: TickCount(usize::from(is_cond)),
            });
        }
        if let RyoData::Expr(expr) = self.0 {
            let is_join =
                joinable_stage && joinable_key && matches!(expr.origin, ExprOrigin::BareRead(_));
            return Ok(PredPreflightCost {
                bytes: TickCount(expr.payload_bytes.0.saturating_add(64_usize).max(slot_size)),
                conds: TickCount(usize::from(!is_join)),
            });
        }
        Err(FaultView(key_attr).with_detail(StarAttr(val_const::ERR_UNSUPPORTED_RYO_PRED)))
    }
}

impl PredPreflightView<'_> {
    /// Zero-allocation preflight for a list-valued inline predicate (`starts_with`/`ends_with`/`matches` vs `text`/`op`/fact).
    fn estimate_list_pred_cost(
        self,
        stage: StarStage,
        key_attr: StarAttr<'_>,
        key_kind: PredKey,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<PredPreflightCost, DslError> {
        if items.is_empty() {
            return Err(FaultView(key_attr).with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY)));
        }
        let slot_size = constants::APPLIED_PRED_BYTES.max(128_usize);
        let args = ArgsView(self.0);
        let is_affix = matches!(
            key_kind,
            PredKey::StartsWith | PredKey::EndsWith | PredKey::Matches
        );
        if is_affix && items.len() >= 2_usize {
            if items.len() > constants::MAX_LOWER_CONDS {
                return Err(FaultView(StarAttr(constants::ERR_LOWER_NODES)).into_error());
            }
            let cond_vec = items
                .len()
                .next_power_of_two()
                .max(4_usize)
                .saturating_mul(constants::MATERIALIZED_COND_BYTES);
            let base = cond_vec.saturating_add(slot_size);
            if base > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            let total = items.iter().try_fold(base, |sum, &child| {
                let text = args.unpack_str(child, key_attr)?;
                let next = sum.saturating_add(text.0.len()).saturating_add(64_usize);
                if next > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(next)
            })?;
            return Ok(PredPreflightCost {
                bytes: TickCount(total),
                conds: TickCount(items.len()),
            });
        }
        let total = items.iter().try_fold(slot_size, |sum, &child| {
            let text = args.unpack_str(child, key_attr)?;
            let next = sum.saturating_add(text.0.len()).saturating_add(24_usize);
            if next > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            Ok(next)
        })?;
        let is_cond = key_kind == PredKey::Line
            || matches!(key_kind, PredKey::Prop(Property::Fact(_)) if stage == StarStage::Contents)
            || matches!(key_kind, PredKey::Prop(prop) if !matches!(prop, Property::Fact(_)));
        Ok(PredPreflightCost {
            bytes: TickCount(total),
            conds: TickCount(usize::from(is_cond)),
        })
    }

    /// Zero-allocation preflight strictly upper-bounding `PredBytesView::bytes` and exact `cond_count` for one kwarg.
    fn estimate_one_pred_cost(
        self,
        stage: StarStage,
        key_attr: StarAttr<'_>,
        val_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<PredPreflightCost, DslError> {
        let slot_size = constants::APPLIED_PRED_BYTES.max(128_usize);
        let key_kind = match val_tables::INLINE_PRED_KEYS
            .binary_search_by_key(&key_attr.0, |&(key_name, _)| key_name)
        {
            Ok(pos) => match val_tables::INLINE_PRED_KEYS.get(pos) {
                Some(&(_, key)) => key,
                None => {
                    return Err(
                        FaultView(StarAttr(val_const::ERR_UNKNOWN_PRED)).with_detail(key_attr)
                    );
                }
            },
            Err(_) => match VocabView(key_attr).lookup_fact_property() {
                VocabLookup::Found(prop) => PredKey::Prop(prop),
                VocabLookup::Unknown => {
                    return Err(
                        FaultView(StarAttr(val_const::ERR_UNKNOWN_PRED)).with_detail(key_attr)
                    );
                }
            },
        };
        let prop_is_cond = matches!(key_kind, PredKey::Prop(Property::Fact(_)) if stage == StarStage::Contents)
            || matches!(key_kind, PredKey::Prop(prop) if !matches!(prop, Property::Fact(_)));
        let cost = match self.0.node(val_idx)? {
            ArgNode::Text(text) => PredPreflightCost {
                bytes: TickCount(
                    text.as_ref()
                        .len()
                        .saturating_add(slot_size)
                        .saturating_add(if key_kind == PredKey::Tag {
                            24_usize
                        } else {
                            0_usize
                        }),
                ),
                conds: TickCount(usize::from(key_kind == PredKey::Line || prop_is_cond)),
            },
            ArgNode::BoolTrue | ArgNode::BoolFalse | ArgNode::Int(_) => {
                let is_bool = matches!(
                    self.0.node(val_idx)?,
                    ArgNode::BoolTrue | ArgNode::BoolFalse
                );
                let is_cond = matches!(key_kind, PredKey::Text | PredKey::Op)
                    || (is_bool && key_kind == PredKey::Line)
                    || prop_is_cond;
                PredPreflightCost {
                    bytes: TickCount(slot_size),
                    conds: TickCount(usize::from(is_cond)),
                }
            }
            ArgNode::List(items) => {
                self.estimate_list_pred_cost(stage, key_attr, key_kind, items.as_slice(), budget)?
            }
            ArgNode::Ryo(data) => {
                RyoPredPreflightView(data).estimate_cost(stage, key_attr, key_kind)?
            }
            ArgNode::None | ArgNode::Tuple(_) | ArgNode::Dict(_) => {
                return Err(
                    FaultView(key_attr).with_detail(StarAttr(val_const::ERR_UNSUPPORTED_PRED_VAL))
                );
            }
        };
        if cost.bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(cost)
    }

    /// Zero-allocation preflight checking cumulative `MAX_LOWER_CONDS` and exact compiled bytes across all predicate kwargs.
    pub(crate) fn preflight_inline_preds(
        self,
        stage: StarStage,
        reserved: ReservedKwargs,
        existing_conds: TickCount,
        budget: DslByteBudget,
    ) -> Result<PredPreflightCost, DslError> {
        let kw = KwargRoleView(reserved);
        let mut spent = 0_usize;
        let mut total_conds = existing_conds;
        for entry in &self.0.named {
            let key_attr = StarAttr(entry.name.as_ref());
            if kw.classify(key_attr) != KwargRole::Predicate {
                continue;
            }
            let rem = DslByteBudget(budget.0.saturating_sub(spent));
            let cost = self.estimate_one_pred_cost(stage, key_attr, entry.value, rem)?;
            total_conds =
                BudgetView(total_conds).add_within_limit(cost.conds, LowerLimitKind::Conds)?;
            spent = spent.saturating_add(cost.bytes.0);
            if spent > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(PredPreflightCost {
            bytes: TickCount(spent),
            conds: TickCount(total_conds.0.saturating_sub(existing_conds.0)),
        })
    }
}
