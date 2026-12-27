//! Scalar expression evaluation and comparison operators for `evaluator`.

use super::super::types::{
    AffixSide, ArithOp, EvalBytes, EvalCtx, EvalInt, EvalReject, Scalar, WinScalar,
};
use super::{prop_eval, scalars};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::{CompiledTupleSet, ConditionRegex};
use crate::direct_match::schema::{CompiledCondition, SourceBytes};
use ryo_language::walk::concepts::syntax_stream::schema::{Compatibility, FloatPrecision};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{Comparison, MatchValue};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::rc::Rc;

/// Apply an ordering comparison operator to a computed `Ordering`.
#[inline]
const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Compare two `ExpressionKey`s, treating structurally compatible keys as equal.
#[inline]
fn compare_expr_keys(
    lhs: &ryo_language::walk::concepts::syntax_stream::schema::ExpressionKey,
    rhs: &ryo_language::walk::concepts::syntax_stream::schema::ExpressionKey,
) -> Ordering {
    if Compatibility::from((lhs, rhs)) == Compatibility::Compatible {
        Ordering::Equal
    } else {
        lhs.cmp(rhs)
    }
}

/// Post-order stack frame for iterative compound `MatchValue` evaluation (zero recursion).
enum EvalFrame<'a> {
    /// Evaluate `expr` and push its resulting scalar onto the value stack.
    Eval(&'a MatchValue),
    /// Lowercase the top byte scalar.
    Lower,
    /// Compute natural-sort key of the top byte scalar.
    NaturalKey,
    /// Compute Unicode character length of the top byte scalar.
    CharLen,
    /// Count all regex matches using compiled regex `rx_idx`.
    CountMatches(usize),
    /// Count distinct regex matches using compiled regex `rx_idx`.
    DistinctMatches(usize),
    /// Strip a literal affix from the top byte scalar.
    StripAffix(&'a [u8], AffixSide),
    /// Concatenate the top two byte scalars (`lhs` below `rhs`).
    Concat,
    /// Apply checked integer arithmetic to the top two numeric scalars.
    Arith(ArithOp),
    /// Encode the top `count` scalars into one canonical tuple byte scalar.
    Tuple(usize),
}

/// Return `Flag::Raised` when `expr` requires iterative post-order reduction.
#[inline]
const fn is_compound_val(expr: &MatchValue) -> Flag {
    if matches!(
        expr,
        MatchValue::Tuple(_)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Post-order scalar value stack for reducing compound `MatchValue` frames.
struct EvalValueStack<'a> {
    /// Compiled inline regexes referenced by `CountMatches`/`DistinctMatches`.
    expr_regexes: &'a [CompiledRegex],
    /// Evaluated operand stack.
    values: Vec<Scalar<'a>>,
}

impl<'a> EvalValueStack<'a> {
    /// Apply one post-order reduction frame against `self.values`.
    fn apply_frame(&mut self, frame: &EvalFrame<'a>) -> Result<(), EvalReject> {
        match *frame {
            EvalFrame::Eval(_) => return Err(EvalReject::Undefined),
            EvalFrame::Lower => {
                let Some(Scalar::Bytes(bytes)) = self.values.pop() else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::lower_scalar(SourceBytes(bytes.0.as_ref())));
            }
            EvalFrame::NaturalKey => {
                let Some(Scalar::Bytes(bytes)) = self.values.pop() else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::natural_key_scalar(SourceBytes(bytes.0.as_ref()))?);
            }
            EvalFrame::CharLen => {
                let Some(Scalar::Bytes(bytes)) = self.values.pop() else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::char_len_scalar(SourceBytes(bytes.0.as_ref()))?);
            }
            EvalFrame::CountMatches(idx) => {
                let Some(Scalar::Bytes(bytes)) = self.values.pop() else {
                    return Err(EvalReject::Undefined);
                };
                let compiled = self.expr_regexes.get(idx).ok_or(EvalReject::Undefined)?;
                let count =
                    prop_eval::regex_count_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
                self.values
                    .push(Scalar::Number(EvalInt(prop_eval::usize_to_i64(count)?)));
            }
            EvalFrame::DistinctMatches(idx) => {
                let Some(Scalar::Bytes(bytes)) = self.values.pop() else {
                    return Err(EvalReject::Undefined);
                };
                let compiled = self.expr_regexes.get(idx).ok_or(EvalReject::Undefined)?;
                let count =
                    scalars::regex_distinct_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
                self.values
                    .push(Scalar::Number(EvalInt(prop_eval::usize_to_i64(count)?)));
            }
            EvalFrame::StripAffix(fix, side) => {
                let Some(Scalar::Bytes(bytes)) = self.values.pop() else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::apply_affix_scalar(bytes, SourceBytes(fix), side)?);
            }
            EvalFrame::Concat => {
                let (Some(Scalar::Bytes(right_bytes)), Some(Scalar::Bytes(left_bytes))) =
                    (self.values.pop(), self.values.pop())
                else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::concat_bytes_scalar(&left_bytes, &right_bytes));
            }
            EvalFrame::Arith(op) => {
                let (Some(Scalar::Number(right_num)), Some(Scalar::Number(left_num))) =
                    (self.values.pop(), self.values.pop())
                else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::arith_scalar(left_num, right_num, op)?);
            }
            EvalFrame::Tuple(count) => {
                let encoded = scalars::encode_tuple_scalar(&mut self.values, count)?;
                self.values.push(encoded);
            }
        }
        Ok(())
    }
}

/// Stateful scalar expression evaluator owning cursor offsets over regexes, windows, and child counts.
struct ScalarEvaluator<'a, N> {
    /// Borrowed candidate row and file evaluation context.
    ctx: &'a EvalCtx<'a, N>,
    /// Compiled inline regexes referenced by `CountMatches`/`DistinctMatches`.
    expr_regexes: &'a [CompiledRegex],
    /// Current index into `expr_regexes`.
    rx_idx: Count,
    /// Precomputed window aggregate values when evaluating a windowed condition.
    win_vals: &'a [Result<WinScalar, EvalReject>],
    /// Current index into `win_vals`.
    win_idx: Count,
    /// Current index into `EvalCtx::child_counts`.
    cc_idx: Count,
}

impl<'a, N> ScalarEvaluator<'a, N>
where
    N: Copy,
{
    /// Evaluate a non-compound leaf or precomputed window `MatchValue` directly with zero allocation.
    fn eval_leaf(&mut self, expr: &'a MatchValue) -> Result<Scalar<'a>, EvalReject> {
        match expr {
            MatchValue::Bytes(text) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
                text.as_ref().as_bytes(),
            )))),
            MatchValue::ByteSet(_) | MatchValue::TupleSet(_) => {
                Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(&[]))))
            }
            MatchValue::Number(num) => Ok(Scalar::Number(EvalInt(i64::from(*num)))),
            MatchValue::Read(slot, prop) => prop_eval::eval_read_val(*slot, *prop, self.ctx),
            MatchValue::Between(left_slot, right_slot) => {
                prop_eval::eval_between(*left_slot, *right_slot, self.ctx)
            }
            MatchValue::LeadingGap(slot) => prop_eval::eval_leading_gap(*slot, self.ctx),
            MatchValue::TrailingGap(slot) => prop_eval::eval_trailing_gap(*slot, self.ctx),
            MatchValue::AncestorCount(slot, kinds) => {
                prop_eval::eval_ancestor_count(*slot, kinds.as_slice(), self.ctx)
            }
            MatchValue::ChildCount(..) => {
                let idx = self.cc_idx.0;
                self.cc_idx.0 += 1;
                let count = self
                    .ctx
                    .child_counts
                    .get(idx)
                    .copied()
                    .ok_or(EvalReject::Undefined)?;
                Ok(Scalar::Number(count))
            }
            MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => {
                self.rx_idx.0 += scalars::count_expr_regexes(expr).0;
                self.cc_idx.0 += scalars::count_child_counts(expr).0;
                if self.win_vals.is_empty() {
                    Ok(Scalar::Number(self.ctx.window?))
                } else {
                    let idx = self.win_idx.0;
                    self.win_idx.0 += 1;
                    match self.win_vals.get(idx).ok_or(EvalReject::Undefined)? {
                        Ok(WinScalar::Number(num)) => Ok(Scalar::Number(*num)),
                        Ok(WinScalar::Bytes(bytes)) => {
                            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(bytes.as_ref()))))
                        }
                        Err(err) => Err(*err),
                    }
                }
            }
            MatchValue::Path(_)
            | MatchValue::Tuple(_)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..) => Err(EvalReject::Undefined),
        }
    }

    /// Evaluate one `MatchValue` expression into a `Scalar` (zero recursion).
    fn eval_val(&mut self, expr: &'a MatchValue) -> Result<Scalar<'a>, EvalReject> {
        if is_compound_val(expr) == Flag::Lowered {
            return self.eval_leaf(expr);
        }
        let mut frames = vec![EvalFrame::Eval(expr)];
        let mut stack = EvalValueStack {
            expr_regexes: self.expr_regexes,
            values: Vec::with_capacity(4),
        };
        while let Some(frame) = frames.pop() {
            let EvalFrame::Eval(cur) = frame else {
                stack.apply_frame(&frame)?;
                continue;
            };
            match cur {
                MatchValue::Lower(inner) => {
                    frames.push(EvalFrame::Lower);
                    frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::NaturalKey(inner) => {
                    frames.push(EvalFrame::NaturalKey);
                    frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::CharLen(inner) => {
                    frames.push(EvalFrame::CharLen);
                    frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::CountMatches(inner, _) => {
                    let idx = self.rx_idx.0;
                    self.rx_idx.0 += 1;
                    frames.push(EvalFrame::CountMatches(idx));
                    frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::DistinctMatches(inner, _) => {
                    let idx = self.rx_idx.0;
                    self.rx_idx.0 += 1;
                    frames.push(EvalFrame::DistinctMatches(idx));
                    frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::StripPrefix(inner, fix) => {
                    frames.push(EvalFrame::StripAffix(
                        fix.as_ref().as_bytes(),
                        AffixSide::Prefix,
                    ));
                    frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::StripSuffix(inner, fix) => {
                    frames.push(EvalFrame::StripAffix(
                        fix.as_ref().as_bytes(),
                        AffixSide::Suffix,
                    ));
                    frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::Concat(lhs, rhs) => {
                    frames.push(EvalFrame::Concat);
                    frames.push(EvalFrame::Eval(rhs));
                    frames.push(EvalFrame::Eval(lhs));
                }
                MatchValue::Add(lhs, rhs) => {
                    frames.push(EvalFrame::Arith(ArithOp::Add));
                    frames.push(EvalFrame::Eval(rhs));
                    frames.push(EvalFrame::Eval(lhs));
                }
                MatchValue::Subtract(lhs, rhs) => {
                    frames.push(EvalFrame::Arith(ArithOp::Sub));
                    frames.push(EvalFrame::Eval(rhs));
                    frames.push(EvalFrame::Eval(lhs));
                }
                MatchValue::Tuple(items) => {
                    frames.push(EvalFrame::Tuple(items.len()));
                    frames.extend(items.iter().rev().map(EvalFrame::Eval));
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..)
                | MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::FirstInFile(_)
                | MatchValue::PrevInFile(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_) => stack.values.push(self.eval_leaf(cur)?),
            }
        }
        stack.values.pop().ok_or(EvalReject::Undefined)
    }
}

/// Evaluate `cond` against `ctx` using precomputed scalar `win_vals`.
pub(super) fn eval_cond_with_windows<N>(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    win_vals: &[Result<WinScalar, EvalReject>],
) -> Result<(), EvalReject>
where
    N: Copy,
{
    let mut evaluator = ScalarEvaluator {
        ctx,
        expr_regexes: &cond.expr_regexes,
        rx_idx: Count(0),
        win_vals,
        win_idx: Count(0),
        cc_idx: Count(0),
    };
    let lhs = evaluator.eval_val(&cond.condition.left)?;
    let rhs = evaluator.eval_val(&cond.condition.right)?;
    compare_scalars(cond, lhs, rhs)
}

/// Evaluate `expr` to a shared owned `WinScalar` for stream and extraction consumers.
pub(super) fn eval_scalar_owned<N>(
    expr: &MatchValue,
    ctx: &EvalCtx<'_, N>,
    expr_regexes: &[CompiledRegex],
    rx_idx: &mut Count,
) -> Result<WinScalar, EvalReject>
where
    N: Copy,
{
    let mut evaluator = ScalarEvaluator {
        ctx,
        expr_regexes,
        rx_idx: *rx_idx,
        win_vals: &[],
        win_idx: Count(0),
        cc_idx: Count(0),
    };
    let result = evaluator.eval_val(expr);
    *rx_idx = evaluator.rx_idx;
    match result? {
        Scalar::Number(num) => Ok(WinScalar::Number(num)),
        Scalar::Bytes(bytes) => Ok(WinScalar::Bytes(Rc::from(bytes.0.as_ref()))),
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}

/// Compare evaluated `lhs` and `rhs` scalars according to `cond.condition.comparison`.
fn compare_scalars(
    cond: &CompiledCondition,
    lhs: Scalar<'_>,
    rhs: Scalar<'_>,
) -> Result<(), EvalReject> {
    match cond.condition.comparison {
        Comparison::Matches | Comparison::Excludes | Comparison::Glob | Comparison::NotGlob => {
            let (Scalar::Bytes(bytes), ConditionRegex::Pattern(pattern)) = (lhs, &cond.regex)
            else {
                return Err(EvalReject::Undefined);
            };
            let want = matches!(
                cond.condition.comparison,
                Comparison::Matches | Comparison::Glob
            );
            if (scalars::regex_is_match(pattern, SourceBytes(&bytes.0)) == Flag::Raised) == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::In | Comparison::NotIn => {
            let Scalar::Bytes(bytes) = lhs else {
                return Err(EvalReject::Undefined);
            };
            let want = cond.condition.comparison == Comparison::In;
            let hit = match (&cond.tuple_set, &cond.condition.right) {
                (CompiledTupleSet::Indexed(set), _) => set.contains(bytes.0.as_ref()),
                (CompiledTupleSet::None, MatchValue::ByteSet(values)) => values
                    .iter()
                    .any(|item| item.as_ref().as_bytes() == bytes.0.as_ref()),
                _ => return Err(EvalReject::Undefined),
            };
            if hit == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {
            let (Scalar::Bytes(left_bytes), Scalar::Bytes(right_bytes)) = (lhs, rhs) else {
                return Err(EvalReject::Undefined);
            };
            let hit = if matches!(
                cond.condition.comparison,
                Comparison::StartsWith | Comparison::NotStartsWith
            ) {
                left_bytes.0.starts_with(&right_bytes.0)
            } else {
                left_bytes.0.ends_with(&right_bytes.0)
            };
            if hit
                == matches!(
                    cond.condition.comparison,
                    Comparison::StartsWith | Comparison::EndsWith
                )
            {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        cmp @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast) => {
            let ord = match (&lhs, &rhs) {
                (Scalar::Number(left_num), Scalar::Number(right_num)) => left_num.cmp(right_num),
                (Scalar::Bytes(left_bytes), Scalar::Bytes(right_bytes)) => {
                    left_bytes.0.as_ref().cmp(right_bytes.0.as_ref())
                }
                (Scalar::Expression(left_expr), Scalar::Expression(right_expr)) => {
                    compare_expr_keys(left_expr, right_expr)
                }
                (
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                    Scalar::Float(right_key, FloatPrecision::Single),
                ) => inferred.as_str().cmp(right_key.0),
                (
                    Scalar::Float(left_key, FloatPrecision::Single),
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                ) => left_key.0.cmp(inferred.as_str()),
                (Scalar::Float(left_key, _), Scalar::Float(right_key, _)) => {
                    left_key.cmp(right_key)
                }
                _ => lhs.cmp(&rhs),
            };
            if apply_ord(cmp, ord) == Flag::Raised {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
    }
}
