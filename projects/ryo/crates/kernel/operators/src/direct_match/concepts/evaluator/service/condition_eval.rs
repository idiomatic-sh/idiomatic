//! Scalar expression evaluation and comparison operators for `evaluator`.

mod compare;
mod scratch;

pub(super) use self::scratch::CondEvalScratch;
use self::scratch::{EVAL_FRAMES_RETAIN_CAP, InlineValueStack};
use super::super::types::{
    AffixSide, ArithOp, EvalBytes, EvalCtx, EvalInt, EvalReject, Scalar, WinScalar,
};
use super::{prop_eval, scalars};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{CompiledCondition, SourceBytes};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchValue;
use std::borrow::Cow;
use std::rc::Rc;

/// Outcome of attempting direct 1-level compound evaluation without frame/value stacks.
enum ShallowEval<'a> {
    /// Expression was 1-level shallow and evaluated directly.
    Hit(Scalar<'a>),
    /// Expression has nesting depth >= 2 and requires iterative stack evaluation.
    Deep,
}

/// Post-order stack frame for iterative compound `MatchValue` evaluation (zero recursion).
pub(super) enum EvalFrame<'a> {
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
    /// Evaluated operand stack (inline for depth <= 8).
    values: InlineValueStack<'a>,
}

impl<'a> EvalValueStack<'a> {
    /// Apply one post-order reduction frame against `self.values`.
    fn apply_frame(&mut self, frame: &EvalFrame<'a>) -> Result<(), EvalReject> {
        match *frame {
            EvalFrame::Eval(_) => return Err(EvalReject::Undefined),
            EvalFrame::Lower => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                self.values.push(scalars::lower_scalar(bytes));
            }
            EvalFrame::NaturalKey => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::natural_key_scalar(SourceBytes(bytes.0.as_ref()))?);
            }
            EvalFrame::CharLen => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::char_len_scalar(SourceBytes(bytes.0.as_ref()))?);
            }
            EvalFrame::CountMatches(idx) => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                let compiled = self.expr_regexes.get(idx).ok_or(EvalReject::Undefined)?;
                let count =
                    prop_eval::regex_count_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
                self.values
                    .push(Scalar::Number(EvalInt(prop_eval::usize_to_i64(count)?)));
            }
            EvalFrame::DistinctMatches(idx) => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                let compiled = self.expr_regexes.get(idx).ok_or(EvalReject::Undefined)?;
                let count =
                    scalars::regex_distinct_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
                self.values
                    .push(Scalar::Number(EvalInt(prop_eval::usize_to_i64(count)?)));
            }
            EvalFrame::StripAffix(fix, side) => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::apply_affix_scalar(bytes, SourceBytes(fix), side)?);
            }
            EvalFrame::Concat => {
                let (Scalar::Bytes(right_bytes), Scalar::Bytes(left_bytes)) =
                    (self.values.pop()?, self.values.pop()?)
                else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::concat_bytes_scalar(&left_bytes, &right_bytes));
            }
            EvalFrame::Arith(op) => {
                let (Scalar::Number(right_num), Scalar::Number(left_num)) =
                    (self.values.pop()?, self.values.pop()?)
                else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::arith_scalar(left_num, right_num, op)?);
            }
            EvalFrame::Tuple(count) => {
                let encoded = self.values.encode_tuple(count)?;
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

    /// Evaluate a single shallow leaf byte operand, returning `ShallowEval::Deep` if `inner` is compound.
    #[inline]
    fn eval_shallow_bytes(&mut self, inner: &'a MatchValue) -> Result<ShallowEval<'a>, EvalReject> {
        if is_compound_val(inner) == Flag::Raised {
            return Ok(ShallowEval::Deep);
        }
        let Scalar::Bytes(bytes) = self.eval_leaf(inner)? else {
            return Err(EvalReject::Undefined);
        };
        Ok(ShallowEval::Hit(Scalar::Bytes(bytes)))
    }

    /// Evaluate a 1-level unary compound expression directly using `out_buf`.
    fn eval_shallow_unary<'b>(
        &mut self,
        expr: &'a MatchValue,
        out_buf: &'b mut Vec<u8>,
    ) -> Result<ShallowEval<'b>, EvalReject>
    where
        'a: 'b,
    {
        let (inner, kind_is_rx) = match expr {
            MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _) => (inner, Flag::Lowered),
            MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                (inner, Flag::Raised)
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::Concat(..)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..) => return Ok(ShallowEval::Deep),
        };
        let ShallowEval::Hit(Scalar::Bytes(bytes)) = self.eval_shallow_bytes(inner)? else {
            return Ok(ShallowEval::Deep);
        };
        let rx_slot = if kind_is_rx == Flag::Raised {
            let idx = self.rx_idx.0;
            self.rx_idx.0 += 1;
            idx
        } else {
            0
        };
        let scalar = match expr {
            MatchValue::Lower(_) => scalars::lower_scalar_into(bytes, out_buf),
            MatchValue::NaturalKey(_) => {
                scalars::natural_key_scalar_into(SourceBytes(bytes.0.as_ref()), out_buf)?
            }
            MatchValue::CharLen(_) => scalars::char_len_scalar(SourceBytes(bytes.0.as_ref()))?,
            MatchValue::StripPrefix(_, fix) => scalars::apply_affix_scalar(
                bytes,
                SourceBytes(fix.as_ref().as_bytes()),
                AffixSide::Prefix,
            )?,
            MatchValue::StripSuffix(_, fix) => scalars::apply_affix_scalar(
                bytes,
                SourceBytes(fix.as_ref().as_bytes()),
                AffixSide::Suffix,
            )?,
            MatchValue::CountMatches(_, _) => {
                let compiled = self
                    .expr_regexes
                    .get(rx_slot)
                    .ok_or(EvalReject::Undefined)?;
                let count =
                    prop_eval::regex_count_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
                Scalar::Number(EvalInt(prop_eval::usize_to_i64(count)?))
            }
            MatchValue::DistinctMatches(_, _) => {
                let compiled = self
                    .expr_regexes
                    .get(rx_slot)
                    .ok_or(EvalReject::Undefined)?;
                let count =
                    scalars::regex_distinct_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
                Scalar::Number(EvalInt(prop_eval::usize_to_i64(count)?))
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::Concat(..)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..) => return Ok(ShallowEval::Deep),
        };
        Ok(ShallowEval::Hit(scalar))
    }

    /// Evaluate a 1-level binary or tuple compound expression directly using `out_buf`.
    fn eval_shallow_compound<'b>(
        &mut self,
        expr: &'a MatchValue,
        out_buf: &'b mut Vec<u8>,
    ) -> Result<ShallowEval<'b>, EvalReject>
    where
        'a: 'b,
    {
        match expr {
            MatchValue::Add(lhs, rhs) => {
                if is_compound_val(lhs) == Flag::Raised || is_compound_val(rhs) == Flag::Raised {
                    return Ok(ShallowEval::Deep);
                }
                let (Scalar::Number(left_num), Scalar::Number(right_num)) =
                    (self.eval_leaf(lhs)?, self.eval_leaf(rhs)?)
                else {
                    return Err(EvalReject::Undefined);
                };
                Ok(ShallowEval::Hit(scalars::arith_scalar(
                    left_num,
                    right_num,
                    ArithOp::Add,
                )?))
            }
            MatchValue::Subtract(lhs, rhs) => {
                if is_compound_val(lhs) == Flag::Raised || is_compound_val(rhs) == Flag::Raised {
                    return Ok(ShallowEval::Deep);
                }
                let (Scalar::Number(left_num), Scalar::Number(right_num)) =
                    (self.eval_leaf(lhs)?, self.eval_leaf(rhs)?)
                else {
                    return Err(EvalReject::Undefined);
                };
                Ok(ShallowEval::Hit(scalars::arith_scalar(
                    left_num,
                    right_num,
                    ArithOp::Sub,
                )?))
            }
            MatchValue::Concat(lhs, rhs) => {
                if is_compound_val(lhs) == Flag::Raised || is_compound_val(rhs) == Flag::Raised {
                    return Ok(ShallowEval::Deep);
                }
                let (Scalar::Bytes(left_bytes), Scalar::Bytes(right_bytes)) =
                    (self.eval_leaf(lhs)?, self.eval_leaf(rhs)?)
                else {
                    return Err(EvalReject::Undefined);
                };
                Ok(ShallowEval::Hit(scalars::concat_bytes_scalar_into(
                    &left_bytes,
                    &right_bytes,
                    out_buf,
                )))
            }
            MatchValue::Tuple(items) => {
                if items
                    .iter()
                    .any(|item| is_compound_val(item) == Flag::Raised)
                {
                    return Ok(ShallowEval::Deep);
                }
                out_buf.clear();
                out_buf.reserve(items.len() * 16);
                for item in items {
                    let val = self.eval_leaf(item)?;
                    scalars::encode_tuple_element_into(out_buf, val)?;
                }
                Ok(ShallowEval::Hit(Scalar::Bytes(EvalBytes(Cow::Borrowed(
                    out_buf.as_slice(),
                )))))
            }
            MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..) => self.eval_shallow_unary(expr, out_buf),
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
            | MatchValue::CountInFile(_) => Ok(ShallowEval::Deep),
        }
    }

    /// Evaluate one `MatchValue` expression into a `Scalar` using reusable `frames` and `out_buf`.
    fn eval_val<'b, 'f>(
        &mut self,
        expr: &'f MatchValue,
        frames: &mut Vec<EvalFrame<'f>>,
        out_buf: &'b mut Vec<u8>,
    ) -> Result<Scalar<'b>, EvalReject>
    where
        'f: 'a,
        'a: 'b,
    {
        if is_compound_val(expr) == Flag::Lowered {
            return self.eval_leaf(expr);
        }
        match self.eval_shallow_compound(expr, out_buf)? {
            ShallowEval::Hit(scalar) => Ok(scalar),
            ShallowEval::Deep => self.eval_deep_val(expr, frames),
        }
    }

    /// Evaluate an arbitrary-depth compound `MatchValue` expression iteratively using `frames`.
    fn eval_deep_val<'f>(
        &mut self,
        expr: &'f MatchValue,
        frames: &mut Vec<EvalFrame<'f>>,
    ) -> Result<Scalar<'a>, EvalReject>
    where
        'f: 'a,
    {
        frames.clear();
        if frames.capacity() > EVAL_FRAMES_RETAIN_CAP {
            frames.shrink_to(EVAL_FRAMES_RETAIN_CAP);
        }
        frames.push(EvalFrame::Eval(expr));
        let mut stack = EvalValueStack {
            expr_regexes: self.expr_regexes,
            values: InlineValueStack::new(),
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
        stack.values.pop()
    }
}

/// Evaluate `cond` against `ctx` using precomputed scalar `win_vals` and reusable `scratch`.
pub(super) fn eval_cond_with_windows<'a, N>(
    cond: &'a CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    win_vals: &[Result<WinScalar, EvalReject>],
    scratch: &mut CondEvalScratch<'a>,
) -> Result<(), EvalReject>
where
    N: Copy,
{
    scratch.reset_frames();
    scratch.reset_bytes();
    let mut evaluator = ScalarEvaluator {
        ctx,
        expr_regexes: &cond.expr_regexes,
        rx_idx: Count(0),
        win_vals,
        win_idx: Count(0),
        cc_idx: Count(0),
    };
    let lhs = evaluator.eval_val(
        &cond.condition.left,
        &mut scratch.frames,
        &mut scratch.lhs_bytes,
    )?;
    let rhs = evaluator.eval_val(
        &cond.condition.right,
        &mut scratch.frames,
        &mut scratch.rhs_bytes,
    )?;
    compare::compare_scalars(cond, lhs, rhs)
}

/// Evaluate `expr` to a shared owned `WinScalar` for stream and extraction consumers using reusable `scratch`.
pub(super) fn eval_scalar_owned<'a, N>(
    expr: &'a MatchValue,
    ctx: &EvalCtx<'_, N>,
    expr_regexes: &[CompiledRegex],
    rx_idx: &mut Count,
    scratch: &mut CondEvalScratch<'a>,
) -> Result<WinScalar, EvalReject>
where
    N: Copy,
{
    scratch.reset_frames();
    scratch.reset_bytes();
    let mut evaluator = ScalarEvaluator {
        ctx,
        expr_regexes,
        rx_idx: *rx_idx,
        win_vals: &[],
        win_idx: Count(0),
        cc_idx: Count(0),
    };
    let result = evaluator.eval_val(expr, &mut scratch.frames, &mut scratch.lhs_bytes);
    *rx_idx = evaluator.rx_idx;
    match result? {
        Scalar::Number(num) => Ok(WinScalar::Number(num)),
        Scalar::Bytes(bytes) => Ok(WinScalar::Bytes(Rc::from(bytes.0.as_ref()))),
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}
