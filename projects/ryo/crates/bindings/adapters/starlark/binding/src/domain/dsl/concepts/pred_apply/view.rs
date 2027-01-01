//! Pure borrowed view compiling inline kwargs into eagerly validated [`AppliedPred`] values.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::ir_expr::types::{
    CondVal, ExprOrigin, InlinePred, ModifierOp, ModifierPayload, PredKey, PredValue,
};
use super::super::ir_handle::types::{AppliedPred, StarStage};
use super::super::ir_ids::types::{StarAttr, StarInt, StarText, TickCount};
use super::super::ir_ops::view::{FaultView, ModifierView};
use super::super::value_text::constants as val_const;
use super::super::vocab::types::ScalarDomainKind;
use super::super::vocab::view::SyntaxDomainView;
use super::types::{AffixKind, CompiledPred, InlineJoinMatch};
use ryo::query::select::{Cond, Expr, NodeVar, Property, SyntaxProperty, ValueMod};

/// Pure `Copy` view parameterizing inline predicate compilation by anchor stage.
#[derive(Clone, Copy)]
pub(crate) struct PredApplyView(pub(crate) StarStage);

/// Pure `Copy` view building one affix (`starts_with`/`ends_with`/`matches`) `AppliedPred` or `Cond`.
#[derive(Clone, Copy)]
struct AffixView(AffixKind);

impl AffixView {
    /// Wrap positive or negated affix text into an [`AppliedPred`].
    fn into_pred(self, value: ValueMod<StarText>) -> AppliedPred {
        match self.0 {
            AffixKind::Prefix => AppliedPred::StartsWith(value),
            AffixKind::Suffix => AppliedPred::EndsWith(value),
            AffixKind::Regex => AppliedPred::Matches(value),
        }
    }

    /// Build a positive scalar [`Cond`] comparing `lhs` against literal `item`.
    fn cond_for(self, lhs: Expr, item: StarAttr<'_>) -> Cond {
        match self.0 {
            AffixKind::Prefix => lhs.starts_with(Expr::text(item.0)),
            AffixKind::Suffix => lhs.ends_with(Expr::text(item.0)),
            AffixKind::Regex => lhs.matches(item.0),
        }
    }
}

/// Pure borrowed view projecting a single `InlinePred` onto its inline join classification.
#[derive(Clone, Copy)]
struct InlinePredView<'a>(&'a InlinePred);

impl InlinePredView<'_> {
    /// Detect whether `self.0` is a bare `PropRef` (or `mod(PropRef)`) inline cross-node join.
    fn match_inline_join(self) -> InlineJoinMatch {
        let self_prop = match self.0.key {
            PredKey::Text | PredKey::StartsWith | PredKey::EndsWith | PredKey::Matches => {
                Property::Text
            }
            PredKey::Op => Property::Op,
            PredKey::Line => Property::Line,
            PredKey::Prop(prop) => prop,
            PredKey::Tag | PredKey::Capture | PredKey::LineHead => {
                return InlineJoinMatch::NotJoin;
            }
        };
        match &self.0.value {
            PredValue::Expr(val) => match val.origin {
                ExprOrigin::BareRead(target_ref) => InlineJoinMatch::Join {
                    self_prop,
                    other: ValueMod::Exact(target_ref),
                },
                ExprOrigin::Flow(_) | ExprOrigin::Compound => InlineJoinMatch::NotJoin,
            },
            PredValue::Modified {
                op,
                payload: ModifierPayload::Expr(val),
            } => match val.origin {
                ExprOrigin::BareRead(target_ref) => InlineJoinMatch::Join {
                    self_prop,
                    other: ModifierView(*op).wrap(target_ref),
                },
                ExprOrigin::Flow(_) | ExprOrigin::Compound => InlineJoinMatch::NotJoin,
            },
            PredValue::Text(_)
            | PredValue::TextList(_)
            | PredValue::Number(_)
            | PredValue::FlagTrue
            | PredValue::FlagFalse
            | PredValue::Modified { .. } => InlineJoinMatch::NotJoin,
        }
    }
}

/// Pure `Copy` view compiling self-node predicates into eagerly validated [`CompiledPred`] values.
#[derive(Clone, Copy)]
struct SelfNodePredView(NodeVar);

impl SelfNodePredView {
    /// Compile a self-node [`CondVal`] comparing `self.0.<prop>` against `pred_value`.
    fn compile_self_cond(
        self,
        prop: Property,
        pred_value: PredValue,
    ) -> Result<CompiledPred, DslError> {
        let lhs = Expr::prop(self.0, prop);
        let (cond, payload_bytes) = match pred_value {
            PredValue::Text(lit) => {
                let bytes = lit.0.len().saturating_add(128_usize);
                (lhs.eq(Expr::text(lit.as_ref())), bytes)
            }
            PredValue::TextList(items) => {
                let bytes = items.iter().fold(128_usize, |acc, item| {
                    acc.saturating_add(item.0.len()).saturating_add(24_usize)
                });
                (
                    lhs.is_in(Expr::text_set(items.iter().map(AsRef::as_ref))),
                    bytes,
                )
            }
            PredValue::Number(num) => (lhs.eq(Expr::num(num.0)), 128_usize),
            PredValue::FlagTrue => (lhs.eq(Expr::num(1_i64)), 128_usize),
            PredValue::FlagFalse => (lhs.eq(Expr::num(0_i64)), 128_usize),
            PredValue::Expr(val) => {
                let bytes = val.payload_bytes.0.saturating_add(64_usize);
                (lhs.eq(val.expr), bytes)
            }
            PredValue::Modified { op, payload } => match payload {
                ModifierPayload::Text(lit) => {
                    let bytes = lit.0.len().saturating_add(128_usize);
                    (
                        ModifierView(op).compare_expr(lhs, Expr::text(lit.as_ref())),
                        bytes,
                    )
                }
                ModifierPayload::TextList(items) => {
                    if op != ModifierOp::Not {
                        return Err(
                            FaultView(StarAttr(val_const::ERR_ORDERED_NO_LIST)).into_error()
                        );
                    }
                    let bytes = items.iter().fold(128_usize, |acc, item| {
                        acc.saturating_add(item.0.len()).saturating_add(24_usize)
                    });
                    (
                        lhs.not_in(Expr::text_set(items.iter().map(AsRef::as_ref))),
                        bytes,
                    )
                }
                ModifierPayload::TupleSet(rows) => {
                    if op != ModifierOp::Not {
                        return Err(
                            FaultView(StarAttr(val_const::ERR_ORDERED_NO_LIST)).into_error()
                        );
                    }
                    let bytes = rows.iter().fold(128_usize, |acc, row| {
                        row.iter().fold(
                            acc.saturating_add(size_of::<Vec<Box<str>>>()),
                            |sum, item| sum.saturating_add(item.0.len()).saturating_add(24_usize),
                        )
                    });
                    (
                        lhs.not_in(Expr::tuple_set(
                            rows.iter().map(|row| row.iter().map(AsRef::as_ref)),
                        )),
                        bytes,
                    )
                }
                ModifierPayload::Number(num) => (
                    ModifierView(op).compare_expr(lhs, Expr::num(num.0)),
                    128_usize,
                ),
                ModifierPayload::Expr(val) => {
                    let bytes = val.payload_bytes.0.saturating_add(64_usize);
                    (ModifierView(op).compare_expr(lhs, val.expr), bytes)
                }
            },
        };
        Ok(CompiledPred::One(AppliedPred::Check(CondVal {
            cond,
            payload_bytes: TickCount(payload_bytes),
        })))
    }

    /// Compile one `starts_with`/`ends_with`/`matches` predicate.
    fn compile_affix(
        self,
        key: PredKey,
        value: PredValue,
        bad_val_err: StarAttr<'_>,
    ) -> Result<CompiledPred, DslError> {
        let affix = AffixView(match key {
            PredKey::StartsWith => AffixKind::Prefix,
            PredKey::EndsWith => AffixKind::Suffix,
            PredKey::Matches
            | PredKey::Text
            | PredKey::Op
            | PredKey::Tag
            | PredKey::Capture
            | PredKey::Line
            | PredKey::LineHead
            | PredKey::Prop(_) => AffixKind::Regex,
        });
        match value {
            PredValue::Text(lit) => Ok(CompiledPred::One(affix.into_pred(ValueMod::exact(lit)))),
            PredValue::TextList(mut items) => {
                if items.len() == 1_usize {
                    match items.pop() {
                        Some(single) => {
                            Ok(CompiledPred::One(affix.into_pred(ValueMod::exact(single))))
                        }
                        None => Ok(CompiledPred::Empty),
                    }
                } else {
                    let var = self.0;
                    let conds = items.len();
                    let cond_vec = conds
                        .next_power_of_two()
                        .max(4_usize)
                        .saturating_mul(constants::MATERIALIZED_COND_BYTES);
                    let str_bytes = items.iter().fold(128_usize, |acc, item| {
                        acc.saturating_add(item.0.len()).saturating_add(64_usize)
                    });
                    let group =
                        Cond::any_of(items.iter().map(|item| {
                            [affix.cond_for(Expr::text_of(var), StarAttr(item.as_ref()))]
                        }));
                    Ok(CompiledPred::One(AppliedPred::CheckAny {
                        group,
                        conds: TickCount(conds),
                        bytes: TickCount(cond_vec.saturating_add(str_bytes)),
                    }))
                }
            }
            PredValue::Modified {
                op: ModifierOp::Not,
                payload: ModifierPayload::Text(lit),
            } => Ok(CompiledPred::One(affix.into_pred(ValueMod::not_(lit)))),
            PredValue::Modified {
                op: ModifierOp::Not,
                payload: ModifierPayload::TextList(items),
            } => Ok(CompiledPred::Many(
                items
                    .into_iter()
                    .map(|item| affix.into_pred(ValueMod::not_(item)))
                    .collect(),
            )),
            PredValue::Number(_)
            | PredValue::FlagTrue
            | PredValue::FlagFalse
            | PredValue::Expr(_)
            | PredValue::Modified { .. } => Err(FaultView(bad_val_err).into_error()),
        }
    }

    /// Compile one `text` predicate across `Contents`, `Line`, or `Ast`.
    fn compile_text(self, value: PredValue) -> Result<CompiledPred, DslError> {
        match value {
            PredValue::Text(lit) => Ok(CompiledPred::One(AppliedPred::Text(ValueMod::exact(lit)))),
            PredValue::TextList(items) => Ok(CompiledPred::One(AppliedPred::TextIn(items))),
            PredValue::Modified {
                op: ModifierOp::Not,
                payload: ModifierPayload::Text(lit),
            } => Ok(CompiledPred::One(AppliedPred::Text(ValueMod::not_(lit)))),
            PredValue::Modified {
                op: ModifierOp::Not,
                payload: ModifierPayload::TextList(items),
            } => Ok(CompiledPred::One(AppliedPred::TextNotIn(items))),
            other @ (PredValue::Number(_)
            | PredValue::FlagTrue
            | PredValue::FlagFalse
            | PredValue::Expr(_)
            | PredValue::Modified { .. }) => self.compile_self_cond(Property::Text, other),
        }
    }

    /// Compile one `op` predicate onto an `Ast` selector.
    fn compile_op(self, value: PredValue) -> Result<CompiledPred, DslError> {
        match value {
            PredValue::Text(op) => Ok(CompiledPred::One(AppliedPred::Op(ValueMod::exact(op)))),
            PredValue::TextList(ops) => Ok(CompiledPred::One(AppliedPred::OpIn(ops))),
            PredValue::Modified {
                op: ModifierOp::Not,
                payload: ModifierPayload::Text(op),
            } => Ok(CompiledPred::One(AppliedPred::Op(ValueMod::not_(op)))),
            PredValue::Modified {
                op: ModifierOp::Not,
                payload: ModifierPayload::TextList(ops),
            } => Ok(CompiledPred::One(AppliedPred::ExcludeOp(ops))),
            other @ (PredValue::Number(_)
            | PredValue::FlagTrue
            | PredValue::FlagFalse
            | PredValue::Expr(_)
            | PredValue::Modified { .. }) => self.compile_self_cond(Property::Op, other),
        }
    }

    /// Compile one `capture`, `tag`, `line`, or `line_head` predicate.
    fn compile_misc(self, pred: InlinePred) -> Result<CompiledPred, DslError> {
        match pred.key {
            PredKey::Capture => match pred.value {
                PredValue::Text(pat) => Ok(CompiledPred::One(AppliedPred::Capture(pat))),
                PredValue::TextList(_)
                | PredValue::Number(_)
                | PredValue::FlagTrue
                | PredValue::FlagFalse
                | PredValue::Expr(_)
                | PredValue::Modified { .. } => {
                    Err(FaultView(StarAttr(val_const::ERR_CAPTURE_STR)).into_error())
                }
            },
            PredKey::Tag => match pred.value {
                PredValue::Text(tag) => Ok(CompiledPred::One(AppliedPred::Tag(vec![tag]))),
                PredValue::TextList(tags) => Ok(CompiledPred::One(AppliedPred::Tag(tags))),
                PredValue::Number(_)
                | PredValue::FlagTrue
                | PredValue::FlagFalse
                | PredValue::Expr(_)
                | PredValue::Modified { .. } => {
                    Err(FaultView(StarAttr(val_const::ERR_TAG_VALUE)).into_error())
                }
            },
            PredKey::Line => match pred.value {
                PredValue::Number(num) => {
                    let Ok(line_no) = usize::try_from(num.0) else {
                        return Err(FaultView(StarAttr(val_const::ERR_LINE_POS_INT)).into_error());
                    };
                    Ok(CompiledPred::One(AppliedPred::LineNum(TickCount(line_no))))
                }
                other @ (PredValue::Text(_)
                | PredValue::TextList(_)
                | PredValue::FlagTrue
                | PredValue::FlagFalse
                | PredValue::Expr(_)
                | PredValue::Modified { .. }) => self.compile_self_cond(Property::Line, other),
            },
            PredKey::LineHead => match pred.value {
                PredValue::FlagTrue => Ok(CompiledPred::One(AppliedPred::LineHead)),
                PredValue::Text(_)
                | PredValue::TextList(_)
                | PredValue::Number(_)
                | PredValue::FlagFalse
                | PredValue::Expr(_)
                | PredValue::Modified { .. } => {
                    Err(FaultView(StarAttr(val_const::ERR_LINE_HEAD_BOOL)).into_error())
                }
            },
            PredKey::Text
            | PredKey::Op
            | PredKey::StartsWith
            | PredKey::EndsWith
            | PredKey::Matches
            | PredKey::Prop(_) => Ok(CompiledPred::Empty),
        }
    }

    /// Compile one `SyntaxProperty` inline fact test or self-condition.
    fn compile_syntax_fact(
        self,
        property: SyntaxProperty,
        value: PredValue,
    ) -> Result<CompiledPred, DslError> {
        let domain = SyntaxDomainView(property).domain();
        match value {
            PredValue::Text(lit) => Ok(CompiledPred::One(AppliedPred::FactText(
                property,
                ValueMod::exact(lit),
            ))),
            PredValue::TextList(items) => {
                Ok(CompiledPred::One(AppliedPred::FactIn(property, items)))
            }
            PredValue::Number(num) => Ok(CompiledPred::One(AppliedPred::FactNum(
                property,
                ValueMod::exact(num),
            ))),
            PredValue::FlagTrue => Ok(CompiledPred::One(AppliedPred::FactNum(
                property,
                ValueMod::exact(StarInt(1_i64)),
            ))),
            PredValue::FlagFalse => Ok(CompiledPred::One(AppliedPred::FactNum(
                property,
                ValueMod::exact(StarInt(0_i64)),
            ))),
            PredValue::Expr(_) => self.compile_self_cond(Property::Fact(property), value),
            PredValue::Modified { op, payload } => match payload {
                ModifierPayload::Text(lit) => Ok(CompiledPred::One(AppliedPred::FactText(
                    property,
                    ModifierView(op).wrap(lit),
                ))),
                ModifierPayload::TextList(items) => {
                    if op != ModifierOp::Not {
                        return Err(
                            FaultView(StarAttr(val_const::ERR_ORDERED_NO_LIST)).into_error()
                        );
                    }
                    Ok(CompiledPred::One(AppliedPred::FactNotIn(property, items)))
                }
                ModifierPayload::Number(num) => {
                    if domain == ScalarDomainKind::Text {
                        return Err(
                            FaultView(StarAttr(val_const::ERR_NUM_ON_TEXT_PROP)).into_error()
                        );
                    }
                    Ok(CompiledPred::One(AppliedPred::FactNum(
                        property,
                        ModifierView(op).wrap(num),
                    )))
                }
                ModifierPayload::Expr(_) => self.compile_self_cond(
                    Property::Fact(property),
                    PredValue::Modified { op, payload },
                ),
                ModifierPayload::TupleSet(_) => {
                    Err(FaultView(StarAttr(val_const::ERR_EXPR_AS_INLINE)).into_error())
                }
            },
        }
    }

    /// Compile one inline predicate under `stage`.
    fn compile_one(self, stage: StarStage, pred: InlinePred) -> Result<CompiledPred, DslError> {
        match stage {
            StarStage::Contents => match pred.key {
                PredKey::StartsWith | PredKey::EndsWith | PredKey::Matches => self.compile_affix(
                    pred.key,
                    pred.value,
                    StarAttr(val_const::ERR_CONTENTS_AFFIX),
                ),
                PredKey::Text => self.compile_text(pred.value),
                PredKey::Capture => self.compile_misc(pred),
                PredKey::Prop(prop) => self.compile_self_cond(prop, pred.value),
                PredKey::Op | PredKey::Tag | PredKey::Line | PredKey::LineHead => {
                    Err(FaultView(StarAttr(val_const::ERR_CONTENTS_FORBIDDEN_PRED)).into_error())
                }
            },
            StarStage::FileGlob | StarStage::DirGlob => Ok(CompiledPred::Empty),
            StarStage::Ast | StarStage::Line => {
                if stage == StarStage::Line && matches!(pred.key, PredKey::Op | PredKey::Tag) {
                    return Err(
                        FaultView(StarAttr(val_const::ERR_LINE_FORBIDDEN_PRED)).into_error()
                    );
                }
                if let InlineJoinMatch::Join { self_prop, other } =
                    InlinePredView(&pred).match_inline_join()
                {
                    return Ok(CompiledPred::One(AppliedPred::PropIs(self_prop, other)));
                }
                match pred.key {
                    PredKey::StartsWith | PredKey::EndsWith | PredKey::Matches => self
                        .compile_affix(pred.key, pred.value, StarAttr(val_const::ERR_AFFIX_VALUE)),
                    PredKey::Text => self.compile_text(pred.value),
                    PredKey::Op => self.compile_op(pred.value),
                    PredKey::Capture | PredKey::Tag | PredKey::Line | PredKey::LineHead => {
                        self.compile_misc(pred)
                    }
                    PredKey::Prop(Property::Fact(property)) => {
                        self.compile_syntax_fact(property, pred.value)
                    }
                    PredKey::Prop(prop) => self.compile_self_cond(prop, pred.value),
                }
            }
        }
    }
}

impl PredApplyView {
    /// Eagerly validate and compile unpacked inline kwargs into an exact-capacity `Vec<AppliedPred>`.
    pub(crate) fn compile_inline_preds(
        self,
        self_var: NodeVar,
        preds: Vec<InlinePred>,
    ) -> Result<Vec<AppliedPred>, DslError> {
        let node = SelfNodePredView(self_var);
        let stage = self.0;
        let capacity = preds.iter().fold(0_usize, |acc, pred| {
            let count = match (&pred.key, &pred.value) {
                (
                    PredKey::StartsWith | PredKey::EndsWith | PredKey::Matches,
                    PredValue::Modified {
                        op: ModifierOp::Not,
                        payload: ModifierPayload::TextList(items),
                    },
                ) => items.len(),
                _ => 1_usize,
            };
            acc.saturating_add(count)
        });
        preds
            .into_iter()
            .try_fold(Vec::with_capacity(capacity), |mut acc, pred| {
                match node.compile_one(stage, pred)? {
                    CompiledPred::Empty => {}
                    CompiledPred::One(item) => acc.push(item),
                    CompiledPred::Many(items) => acc.extend(items),
                }
                Ok(acc)
            })
    }
}

/// Pure `Copy` view estimating materialized native byte cost of a compiled [`AppliedPred`] slice.
#[derive(Clone, Copy)]
pub(crate) struct PredBytesView<'a>(pub(crate) &'a [AppliedPred]);

impl PredBytesView<'_> {
    /// Sum owned text bytes and exact `AppliedPred` backing storage across all predicates in `self.0`.
    pub(crate) fn bytes(self) -> TickCount {
        let slot_size = constants::APPLIED_PRED_BYTES;
        let total = self.0.iter().fold(0_usize, |acc, pred| {
            let item = match pred {
                AppliedPred::Text(val)
                | AppliedPred::StartsWith(val)
                | AppliedPred::EndsWith(val)
                | AppliedPred::Matches(val)
                | AppliedPred::Op(val)
                | AppliedPred::FactText(_, val) => {
                    let text_len = match val {
                        ValueMod::Exact(text)
                        | ValueMod::Not(text)
                        | ValueMod::Gt(text)
                        | ValueMod::Ge(text)
                        | ValueMod::Lt(text)
                        | ValueMod::Le(text) => text.0.len(),
                    };
                    text_len.saturating_add(slot_size)
                }
                AppliedPred::TextIn(items)
                | AppliedPred::TextNotIn(items)
                | AppliedPred::Tag(items)
                | AppliedPred::OpIn(items)
                | AppliedPred::ExcludeOp(items)
                | AppliedPred::FactIn(_, items)
                | AppliedPred::FactNotIn(_, items) => items.iter().fold(slot_size, |sum, text| {
                    sum.saturating_add(text.0.len()).saturating_add(24_usize)
                }),
                AppliedPred::Capture(pat) => pat.0.len().saturating_add(slot_size),
                AppliedPred::LineNum(_)
                | AppliedPred::LineHead
                | AppliedPred::PropIs(..)
                | AppliedPred::FactNum(..) => slot_size,
                AppliedPred::Check(cond) => cond.payload_bytes.0.max(slot_size),
                AppliedPred::CheckAny { bytes, .. } => bytes.0.max(slot_size),
            };
            acc.saturating_add(item)
        });
        TickCount(total)
    }

    /// Count clause-level conditions (`Check`, `CheckAny` branches, and negated affix expansions) in `self.0`.
    pub(crate) fn cond_count(self) -> TickCount {
        let count = self.0.iter().fold(0_usize, |acc, pred| {
            let added = match pred {
                AppliedPred::Check(_)
                | AppliedPred::StartsWith(ValueMod::Not(_))
                | AppliedPred::EndsWith(ValueMod::Not(_))
                | AppliedPred::Matches(ValueMod::Not(_)) => 1_usize,
                AppliedPred::CheckAny { conds, .. } => conds.0,
                AppliedPred::Text(_)
                | AppliedPred::TextIn(_)
                | AppliedPred::TextNotIn(_)
                | AppliedPred::StartsWith(_)
                | AppliedPred::EndsWith(_)
                | AppliedPred::Matches(_)
                | AppliedPred::Capture(_)
                | AppliedPred::Tag(_)
                | AppliedPred::LineNum(_)
                | AppliedPred::LineHead
                | AppliedPred::Op(_)
                | AppliedPred::OpIn(_)
                | AppliedPred::ExcludeOp(_)
                | AppliedPred::PropIs(..)
                | AppliedPred::FactText(..)
                | AppliedPred::FactIn(..)
                | AppliedPred::FactNotIn(..)
                | AppliedPred::FactNum(..) => 0_usize,
            };
            acc.saturating_add(added)
        });
        TickCount(count)
    }
}
