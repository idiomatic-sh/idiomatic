//! Scalar expression evaluation and comparison operators for `evaluator`.

use super::super::schema::{
    AffixSide, ArithOp, EvalBytes, EvalFrame, EvalInt, EvalReject, RegexSlotIndex, Scalar,
    ShallowEval, SharedBytes, TupleArity,
};
use super::super::types::{
    CondEvalScratch, EvalByteBuf, EvalCtx, EvalValueStack, ScalarEvaluator, WinScalar,
};
use super::condition_compare;
use super::condition_scratch::{self, EVAL_FRAMES_RETAIN_CAP};
use super::{prop_eval, scalars};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, SourceBytes};
use crate::direct_match::schema::CompiledCondition;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchValue;
use std::borrow::Cow;
use std::rc::Rc;

/// Initial byte capacity multiplier per tuple item during shallow tuple encoding.
const TUPLE_BYTES_PER_ITEM: usize = 16;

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
                let compiled = self.expr_regexes.get(idx.0).ok_or(EvalReject::Undefined)?;
                let count = prop_eval::regex_count_matches(compiled, SourceBytes(bytes.0.as_ref()));
                self.values
                    .push(Scalar::Number(prop_eval::count_to_eval_int(count)?));
            }
            EvalFrame::DistinctMatches(idx) => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                let compiled = self.expr_regexes.get(idx.0).ok_or(EvalReject::Undefined)?;
                let count =
                    scalars::regex_distinct_matches(compiled, SourceBytes(bytes.0.as_ref()));
                self.values
                    .push(Scalar::Number(prop_eval::count_to_eval_int(count)?));
            }
            EvalFrame::StripAffix(fix, side) => {
                let Scalar::Bytes(bytes) = self.values.pop()? else {
                    return Err(EvalReject::Undefined);
                };
                self.values
                    .push(scalars::apply_affix_scalar(bytes, fix, side)?);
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

impl<'a, 'c, N> ScalarEvaluator<'a, 'c, '_, N>
where
    'a: 'c,
    N: Copy,
{
    /// Evaluate a non-compound leaf or precomputed window `MatchValue` directly with zero allocation.
    fn eval_leaf(&mut self, expr: &'a MatchValue) -> Result<Scalar<'c>, EvalReject> {
        match expr {
            MatchValue::Bytes(text) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
                text.as_ref().as_bytes(),
            )))),
            MatchValue::ByteSet(_) | MatchValue::TupleSet(_) => {
                Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(&[]))))
            }
            MatchValue::Number(num) => Ok(Scalar::Number(EvalInt(i64::from(*num)))),
            MatchValue::Read(slot, prop) => self.ctx.eval_read_val(*slot, *prop),
            MatchValue::Between(left_slot, right_slot) => {
                self.ctx.eval_between(*left_slot, *right_slot)
            }
            MatchValue::LeadingGap(slot) => self.ctx.eval_leading_gap(*slot),
            MatchValue::TrailingGap(slot) => self.ctx.eval_trailing_gap(*slot),
            MatchValue::AncestorCount(slot, kinds) => {
                self.ctx.eval_ancestor_count(*slot, kinds.as_slice())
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
                            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(bytes.0.as_ref()))))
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

    /// Apply the unary transform of `expr` to evaluated `bytes` using `out_buf`.
    fn apply_shallow_unary<'b>(
        &self,
        expr: &'a MatchValue,
        bytes: EvalBytes<'c>,
        rx_slot: Count,
        out_buf: &'b mut EvalByteBuf,
    ) -> Result<ShallowEval<'b>, EvalReject>
    where
        'c: 'b,
    {
        let scalar = match expr {
            MatchValue::Lower(_) => out_buf.lower_scalar_into(bytes),
            MatchValue::NaturalKey(_) => {
                out_buf.natural_key_scalar_into(SourceBytes(bytes.0.as_ref()))?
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
                    .get(rx_slot.0)
                    .ok_or(EvalReject::Undefined)?;
                let count = prop_eval::regex_count_matches(compiled, SourceBytes(bytes.0.as_ref()));
                Scalar::Number(prop_eval::count_to_eval_int(count)?)
            }
            MatchValue::DistinctMatches(_, _) => {
                let compiled = self
                    .expr_regexes
                    .get(rx_slot.0)
                    .ok_or(EvalReject::Undefined)?;
                let count =
                    scalars::regex_distinct_matches(compiled, SourceBytes(bytes.0.as_ref()));
                Scalar::Number(prop_eval::count_to_eval_int(count)?)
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

    /// Evaluate a 1-level unary compound expression directly using `out_buf`.
    fn eval_shallow_unary<'b>(
        &mut self,
        expr: &'a MatchValue,
        out_buf: &'b mut EvalByteBuf,
    ) -> Result<ShallowEval<'b>, EvalReject>
    where
        'c: 'b,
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
        if is_compound_val(inner) == Flag::Raised {
            return Ok(ShallowEval::Deep);
        }
        let Scalar::Bytes(bytes) = self.eval_leaf(inner)? else {
            return Err(EvalReject::Undefined);
        };
        let rx_slot = if kind_is_rx == Flag::Raised {
            let idx = self.rx_idx;
            self.rx_idx.0 += 1;
            idx
        } else {
            Count(0)
        };
        self.apply_shallow_unary(expr, bytes, rx_slot, out_buf)
    }

    /// Evaluate a 1-level binary or tuple compound expression directly using `out_buf`.
    fn eval_shallow_binary<'b>(
        &mut self,
        expr: &'a MatchValue,
        out_buf: &'b mut EvalByteBuf,
    ) -> Result<ShallowEval<'b>, EvalReject>
    where
        'c: 'b,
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
                Ok(ShallowEval::Hit(
                    out_buf.concat_bytes_scalar_into(&left_bytes, &right_bytes),
                ))
            }
            MatchValue::Tuple(items) => {
                if items
                    .iter()
                    .any(|item| is_compound_val(item) == Flag::Raised)
                {
                    return Ok(ShallowEval::Deep);
                }
                out_buf.0.clear();
                out_buf.0.reserve(items.len() * TUPLE_BYTES_PER_ITEM);
                for item in items {
                    let val = self.eval_leaf(item)?;
                    out_buf.encode_tuple_element(val)?;
                }
                Ok(ShallowEval::Hit(Scalar::Bytes(EvalBytes(Cow::Borrowed(
                    out_buf.0.as_slice(),
                )))))
            }
            MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::Path(_)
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

    /// Evaluate an arbitrary-depth compound `MatchValue` expression iteratively using `self.frames`.
    fn eval_deep_val(&mut self, expr: &'a MatchValue) -> Result<Scalar<'c>, EvalReject> {
        self.frames.clear();
        if self.frames.capacity() > EVAL_FRAMES_RETAIN_CAP {
            self.frames.shrink_to(EVAL_FRAMES_RETAIN_CAP);
        }
        self.frames.push(EvalFrame::Eval(expr));
        let mut stack = EvalValueStack {
            expr_regexes: self.expr_regexes,
            values: condition_scratch::empty_inline_stack(),
        };
        while let Some(frame) = self.frames.pop() {
            let EvalFrame::Eval(cur) = frame else {
                stack.apply_frame(&frame)?;
                continue;
            };
            match cur {
                MatchValue::Lower(inner) => {
                    self.frames.push(EvalFrame::Lower);
                    self.frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::NaturalKey(inner) => {
                    self.frames.push(EvalFrame::NaturalKey);
                    self.frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::CharLen(inner) => {
                    self.frames.push(EvalFrame::CharLen);
                    self.frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::CountMatches(inner, _) => {
                    let idx = RegexSlotIndex(self.rx_idx.0);
                    self.rx_idx.0 += 1;
                    self.frames.push(EvalFrame::CountMatches(idx));
                    self.frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::DistinctMatches(inner, _) => {
                    let idx = RegexSlotIndex(self.rx_idx.0);
                    self.rx_idx.0 += 1;
                    self.frames.push(EvalFrame::DistinctMatches(idx));
                    self.frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::StripPrefix(inner, fix) => {
                    self.frames.push(EvalFrame::StripAffix(
                        SourceBytes(fix.as_ref().as_bytes()),
                        AffixSide::Prefix,
                    ));
                    self.frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::StripSuffix(inner, fix) => {
                    self.frames.push(EvalFrame::StripAffix(
                        SourceBytes(fix.as_ref().as_bytes()),
                        AffixSide::Suffix,
                    ));
                    self.frames.push(EvalFrame::Eval(inner));
                }
                MatchValue::Concat(lhs, rhs) => {
                    self.frames.push(EvalFrame::Concat);
                    self.frames.push(EvalFrame::Eval(rhs));
                    self.frames.push(EvalFrame::Eval(lhs));
                }
                MatchValue::Add(lhs, rhs) => {
                    self.frames.push(EvalFrame::Arith(ArithOp::Add));
                    self.frames.push(EvalFrame::Eval(rhs));
                    self.frames.push(EvalFrame::Eval(lhs));
                }
                MatchValue::Subtract(lhs, rhs) => {
                    self.frames.push(EvalFrame::Arith(ArithOp::Sub));
                    self.frames.push(EvalFrame::Eval(rhs));
                    self.frames.push(EvalFrame::Eval(lhs));
                }
                MatchValue::Tuple(items) => {
                    self.frames.push(EvalFrame::Tuple(TupleArity(items.len())));
                    self.frames.extend(items.iter().rev().map(EvalFrame::Eval));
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

    /// Evaluate one `MatchValue` expression directly into `out_buf` (shallow) or via `self.frames` (deep).
    pub(super) fn eval_val_into<'b>(
        &mut self,
        expr: &'a MatchValue,
        out_buf: &'b mut EvalByteBuf,
    ) -> Result<Scalar<'b>, EvalReject>
    where
        'c: 'b,
    {
        if is_compound_val(expr) == Flag::Lowered {
            return self.eval_leaf(expr);
        }
        let shallow = match expr {
            MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..) => self.eval_shallow_unary(expr, out_buf)?,
            MatchValue::Add(..)
            | MatchValue::Subtract(..)
            | MatchValue::Concat(..)
            | MatchValue::Tuple(_) => self.eval_shallow_binary(expr, out_buf)?,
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
            | MatchValue::CountInFile(_) => ShallowEval::Deep,
        };
        match shallow {
            ShallowEval::Hit(scalar) => Ok(scalar),
            ShallowEval::Deep => self.eval_deep_val(expr),
        }
    }
}

impl<'a> CondEvalScratch<'a> {
    /// Evaluate `cond` against `ctx` without precomputed scalar window values.
    pub(super) fn eval_cond<'c, N>(
        &mut self,
        cond: &'a CompiledCondition,
        ctx: &'c EvalCtx<'c, N>,
    ) -> Result<(), EvalReject>
    where
        'a: 'c,
        N: Copy,
    {
        self.eval_cond_with_windows(cond, ctx, &[])
    }

    /// Evaluate `cond` against `ctx` using precomputed scalar `win_vals`.
    pub(super) fn eval_cond_with_windows<'c, N>(
        &mut self,
        cond: &'a CompiledCondition,
        ctx: &'c EvalCtx<'c, N>,
        win_vals: &'c [Result<WinScalar, EvalReject>],
    ) -> Result<(), EvalReject>
    where
        'a: 'c,
        N: Copy,
    {
        self.reset_frames();
        self.reset_bytes();
        let mut evaluator = ScalarEvaluator {
            ctx,
            expr_regexes: &cond.expr_regexes,
            rx_idx: Count(0),
            win_vals,
            win_idx: Count(0),
            cc_idx: Count(0),
            frames: &mut self.frames,
        };
        let lhs = evaluator.eval_val_into(&cond.condition.left, &mut self.lhs_bytes)?;
        let rhs = evaluator.eval_val_into(&cond.condition.right, &mut self.rhs_bytes)?;
        condition_compare::compare_scalars(cond, lhs, rhs)
    }

    /// Evaluate `expr` to a shared owned `WinScalar` for stream and extraction consumers.
    pub(super) fn eval_scalar_owned<'c, N>(
        &mut self,
        expr: &'a MatchValue,
        ctx: &'c EvalCtx<'c, N>,
        expr_regexes: &'c [CompiledRegex],
        rx_idx: &mut Count,
    ) -> Result<WinScalar, EvalReject>
    where
        'a: 'c,
        N: Copy,
    {
        self.reset_frames();
        self.reset_bytes();
        let mut evaluator = ScalarEvaluator {
            ctx,
            expr_regexes,
            rx_idx: *rx_idx,
            win_vals: &[],
            win_idx: Count(0),
            cc_idx: Count(0),
            frames: &mut self.frames,
        };
        let result = evaluator.eval_val_into(expr, &mut self.lhs_bytes);
        *rx_idx = evaluator.rx_idx;
        match result? {
            Scalar::Number(num) => Ok(WinScalar::Number(num)),
            Scalar::Bytes(bytes) => Ok(WinScalar::Bytes(SharedBytes(Rc::from(bytes.0.as_ref())))),
            Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
        }
    }
}
