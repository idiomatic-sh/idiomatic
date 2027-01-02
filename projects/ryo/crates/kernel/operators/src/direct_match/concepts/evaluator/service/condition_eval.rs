//! Unified zero-alloc scalar expression evaluator, scratch stack, and comparison operators.

use super::super::schema::{
    AffixSide, ArithOp, EvalBytes, EvalFrame, EvalInt, EvalReject, IdxRange, Scalar, SharedBytes,
    StackVal,
};
use super::super::types::{
    CondEvalScratch, EvalByteBuf, EvalCtx, EvalValueStack, InlineValueStack, ScalarEvaluator,
    WinScalar,
};
use super::{prop_eval, scalars};
use crate::direct_match::concepts::program_ir::schema::{CompiledTupleSet, ConditionRegex};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, SourceBytes};
use crate::direct_match::schema::CompiledCondition;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKey, ExpressionKeyPair, FloatPrecision,
};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{Comparison, MatchValue};
use std::array;
use std::cmp::Ordering;
use std::rc::Rc;

/// High-water retain capacity for reusable post-order condition-evaluation frames.
const EVAL_FRAMES_RETAIN_CAP: usize = 64;
/// High-water retain capacity for reusable LHS/RHS byte transform scratch buffers.
const EVAL_BYTES_RETAIN_CAP: usize = 1_024;
/// Initial byte capacity multiplier per tuple element during canonical tuple encoding.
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

/// Compare two `ExpressionKey`s, treating structurally compatible keys as equal.
#[inline]
fn compare_expr_keys(lhs: &ExpressionKey, rhs: &ExpressionKey) -> Ordering {
    if Compatibility::from(ExpressionKeyPair {
        left: lhs,
        right: rhs,
    }) == Compatibility::Compatible
    {
        Ordering::Equal
    } else {
        lhs.cmp(rhs)
    }
}

/// Compare evaluated `lhs` and `rhs` scalars according to `cond.condition.comparison`.
fn compare_scalars(
    cond: &CompiledCondition,
    lhs: Scalar<'_>,
    rhs: Scalar<'_>,
) -> Result<(), EvalReject> {
    let ok = match cond.condition.comparison {
        Comparison::Matches | Comparison::Excludes | Comparison::Glob | Comparison::NotGlob => {
            let (Scalar::Bytes(bytes), ConditionRegex::Pattern(pattern)) = (lhs, &cond.regex)
            else {
                return Err(EvalReject::Undefined);
            };
            (scalars::regex_is_match(pattern, SourceBytes(bytes.0)) == Flag::Raised)
                == matches!(
                    cond.condition.comparison,
                    Comparison::Matches | Comparison::Glob
                )
        }
        Comparison::In | Comparison::NotIn => {
            let Scalar::Bytes(bytes) = lhs else {
                return Err(EvalReject::Undefined);
            };
            let hit = match (&cond.tuple_set, &cond.condition.right) {
                (CompiledTupleSet::Indexed(set), _) => set.contains(bytes.0),
                (CompiledTupleSet::None, MatchValue::ByteSet(values)) => values
                    .iter()
                    .any(|item| item.as_ref().as_bytes() == bytes.0),
                _ => return Err(EvalReject::Undefined),
            };
            hit == (cond.condition.comparison == Comparison::In)
        }
        Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {
            let (Scalar::Bytes(left), Scalar::Bytes(right)) = (lhs, rhs) else {
                return Err(EvalReject::Undefined);
            };
            let hit = if matches!(
                cond.condition.comparison,
                Comparison::StartsWith | Comparison::NotStartsWith
            ) {
                left.0.starts_with(right.0)
            } else {
                left.0.ends_with(right.0)
            };
            hit == matches!(
                cond.condition.comparison,
                Comparison::StartsWith | Comparison::EndsWith
            )
        }
        cmp @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast) => {
            let ord = match (&lhs, &rhs) {
                (Scalar::Number(left), Scalar::Number(right)) => left.cmp(right),
                (Scalar::Bytes(left), Scalar::Bytes(right)) => left.0.cmp(right.0),
                (Scalar::Expression(left), Scalar::Expression(right)) => {
                    compare_expr_keys(left, right)
                }
                (
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                    Scalar::Float(right, FloatPrecision::Single),
                ) => inferred.as_bytes().cmp(right.0),
                (
                    Scalar::Float(left, FloatPrecision::Single),
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                ) => left.0.cmp(inferred.as_bytes()),
                (Scalar::Float(left, _), Scalar::Float(right, _)) => left.cmp(right),
                _ => lhs.cmp(&rhs),
            };
            match cmp {
                Comparison::Equal => ord == Ordering::Equal,
                Comparison::Unequal => ord != Ordering::Equal,
                Comparison::Less => ord == Ordering::Less,
                Comparison::Greater => ord == Ordering::Greater,
                Comparison::AtMost => ord != Ordering::Greater,
                Comparison::AtLeast => ord != Ordering::Less,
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
            }
        }
    };
    if ok {
        Ok(())
    } else {
        Err(EvalReject::Mismatch)
    }
}

/// Convert a leaf `Scalar` into a `StackVal`.
#[inline]
const fn scalar_to_stack_val(val: Scalar<'_>) -> StackVal<'_> {
    match val {
        Scalar::Number(num) => StackVal::Number(num),
        Scalar::Bytes(bytes) => StackVal::Borrowed(bytes),
        Scalar::Expression(expr_key) => StackVal::Expression(expr_key),
        Scalar::Float(key, precision) => StackVal::Float(key, precision),
    }
}

/// Construct an empty inline value stack with zero heap allocations.
#[inline]
fn empty_inline_stack<'a>() -> InlineValueStack<'a> {
    InlineValueStack {
        inline: array::from_fn(|_| StackVal::Number(EvalInt(0))),
        inline_len: Count(0),
        overflow: Vec::new(),
    }
}

impl<'a> InlineValueStack<'a> {
    /// Push one evaluated `StackVal` onto the stack.
    #[inline]
    fn push(&mut self, val: StackVal<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = val;
            self.inline_len.0 += 1;
        } else {
            self.overflow.push(val);
        }
    }

    /// Pop the top evaluated `StackVal` from the stack.
    #[inline]
    fn pop(&mut self) -> Result<StackVal<'a>, EvalReject> {
        if let Some(val) = self.overflow.pop() {
            return Ok(val);
        }
        let prev = self
            .inline_len
            .0
            .checked_sub(1)
            .ok_or(EvalReject::Undefined)?;
        self.inline_len = Count(prev);
        self.inline.get(prev).copied().ok_or(EvalReject::Undefined)
    }

    /// Encode the trailing `count` stack values into `out_buf` with zero heap allocation.
    fn encode_tuple(
        &mut self,
        count: Count,
        out_buf: &mut EvalByteBuf,
    ) -> Result<StackVal<'a>, EvalReject> {
        let base = (self.inline_len.0 + self.overflow.len())
            .checked_sub(count.0)
            .ok_or(EvalReject::Undefined)?;
        let start = out_buf.0.len();
        out_buf.0.reserve(count.0 * TUPLE_BYTES_PER_ITEM);
        if base < self.inline_len.0 {
            for idx in base..self.inline_len.0 {
                let val = self.inline.get(idx).copied().ok_or(EvalReject::Undefined)?;
                out_buf.encode_tuple_val(val)?;
            }
            self.inline_len = Count(base);
            for val in self.overflow.drain(..) {
                out_buf.encode_tuple_val(val)?;
            }
        } else {
            for val in self.overflow.drain((base - self.inline_len.0)..) {
                out_buf.encode_tuple_val(val)?;
            }
        }
        Ok(StackVal::Scratch(IdxRange {
            start: Count(start),
            end: Count(out_buf.0.len()),
        }))
    }
}

impl<'a> EvalValueStack<'a, '_> {
    /// Apply one post-order reduction frame against `self.values` and `self.out_buf`.
    fn apply_frame(&mut self, frame: &EvalFrame<'a>) -> Result<(), EvalReject> {
        let reduced = match *frame {
            EvalFrame::Eval(_) => return Err(EvalReject::Undefined),
            EvalFrame::Lower => {
                let val = self.values.pop()?;
                self.out_buf.lower_val(val)?
            }
            EvalFrame::NaturalKey => {
                let val = self.values.pop()?;
                self.out_buf.natural_key_val(val)?
            }
            EvalFrame::CharLen => {
                let val = self.values.pop()?;
                StackVal::Number(scalars::char_len_int(self.out_buf.slice_val(val)?)?)
            }
            EvalFrame::CountMatches(idx) => {
                let val = self.values.pop()?;
                let compiled = self.expr_regexes.get(idx.0).ok_or(EvalReject::Undefined)?;
                StackVal::Number(prop_eval::count_to_eval_int(
                    prop_eval::regex_count_matches(compiled, self.out_buf.slice_val(val)?),
                )?)
            }
            EvalFrame::DistinctMatches(idx) => {
                let val = self.values.pop()?;
                let compiled = self.expr_regexes.get(idx.0).ok_or(EvalReject::Undefined)?;
                StackVal::Number(prop_eval::count_to_eval_int(
                    scalars::regex_distinct_matches(compiled, self.out_buf.slice_val(val)?),
                )?)
            }
            EvalFrame::StripAffix(fix, side) => {
                let val = self.values.pop()?;
                self.out_buf.strip_affix_val(val, fix, side)?
            }
            EvalFrame::Concat => {
                let right = self.values.pop()?;
                let left = self.values.pop()?;
                self.out_buf.concat_vals(left, right)?
            }
            EvalFrame::Arith(op) => {
                let (StackVal::Number(right), StackVal::Number(left)) =
                    (self.values.pop()?, self.values.pop()?)
                else {
                    return Err(EvalReject::Undefined);
                };
                StackVal::Number(scalars::arith_int(left, right, op)?)
            }
            EvalFrame::Tuple(count) => self.values.encode_tuple(count, self.out_buf)?,
        };
        self.values.push(reduced);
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
            MatchValue::Bytes(text) => Ok(Scalar::Bytes(EvalBytes(text.as_ref().as_bytes()))),
            MatchValue::ByteSet(_) | MatchValue::TupleSet(_) => Ok(Scalar::Bytes(EvalBytes(&[]))),
            MatchValue::Number(num) => Ok(Scalar::Number(EvalInt(i64::from(*num)))),
            MatchValue::Read(slot, prop) => self.ctx.eval_read_val(*slot, *prop),
            MatchValue::Between(lhs, rhs) => self.ctx.eval_between(*lhs, *rhs),
            MatchValue::LeadingGap(slot) => self.ctx.eval_leading_gap(*slot),
            MatchValue::TrailingGap(slot) => self.ctx.eval_trailing_gap(*slot),
            MatchValue::AncestorCount(slot, kinds) => {
                self.ctx.eval_ancestor_count(*slot, kinds.as_slice())
            }
            MatchValue::ChildCount(..) => {
                let idx = self.cc_idx.0;
                self.cc_idx.0 += 1;
                self.ctx
                    .child_counts
                    .get(idx)
                    .copied()
                    .map(Scalar::Number)
                    .ok_or(EvalReject::Undefined)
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
                            Ok(Scalar::Bytes(EvalBytes(bytes.0.as_ref())))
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

    /// Push post-order reduction frames for compound `cur` or evaluate a leaf directly onto `stack`.
    fn expand_frame(
        &mut self,
        cur: &'a MatchValue,
        stack: &mut EvalValueStack<'c, '_>,
    ) -> Result<(), EvalReject> {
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
                let idx = self.rx_idx;
                self.rx_idx.0 += 1;
                self.frames.push(EvalFrame::CountMatches(idx));
                self.frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::DistinctMatches(inner, _) => {
                let idx = self.rx_idx;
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
                self.frames.push(EvalFrame::Tuple(Count(items.len())));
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
            | MatchValue::CountInFile(_) => {
                stack.values.push(scalar_to_stack_val(self.eval_leaf(cur)?));
            }
        }
        Ok(())
    }

    /// Evaluate any `MatchValue` expression with zero steady-state allocations at arbitrary depth.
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
        self.frames.clear();
        if self.frames.capacity() > EVAL_FRAMES_RETAIN_CAP {
            self.frames.shrink_to(EVAL_FRAMES_RETAIN_CAP);
        }
        self.frames.push(EvalFrame::Eval(expr));
        let final_val = {
            let mut stack = EvalValueStack {
                expr_regexes: self.expr_regexes,
                values: empty_inline_stack(),
                out_buf,
            };
            while let Some(frame) = self.frames.pop() {
                if let EvalFrame::Eval(cur) = frame {
                    self.expand_frame(cur, &mut stack)?;
                } else {
                    stack.apply_frame(&frame)?;
                }
            }
            stack.values.pop()?
        };
        match final_val {
            StackVal::Number(num) => Ok(Scalar::Number(num)),
            StackVal::Borrowed(bytes) => Ok(Scalar::Bytes(bytes)),
            StackVal::Scratch(range) => Ok(Scalar::Bytes(EvalBytes(
                out_buf
                    .0
                    .get(range.start.0..range.end.0)
                    .ok_or(EvalReject::Undefined)?,
            ))),
            StackVal::Expression(expr_key) => Ok(Scalar::Expression(expr_key)),
            StackVal::Float(key, precision) => Ok(Scalar::Float(key, precision)),
        }
    }
}

impl<'a> CondEvalScratch<'a> {
    /// Reset `frames`, `lhs_bytes`, and `rhs_bytes`, capping oversized capacities.
    #[inline]
    fn reset_eval_scratch(&mut self) {
        self.frames.clear();
        if self.frames.capacity() > EVAL_FRAMES_RETAIN_CAP {
            self.frames.shrink_to(EVAL_FRAMES_RETAIN_CAP);
        }
        self.lhs_bytes.0.clear();
        if self.lhs_bytes.0.capacity() > EVAL_BYTES_RETAIN_CAP {
            self.lhs_bytes.0.shrink_to(EVAL_BYTES_RETAIN_CAP);
        }
        self.rhs_bytes.0.clear();
        if self.rhs_bytes.0.capacity() > EVAL_BYTES_RETAIN_CAP {
            self.rhs_bytes.0.shrink_to(EVAL_BYTES_RETAIN_CAP);
        }
    }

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
        self.reset_eval_scratch();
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
        compare_scalars(cond, lhs, rhs)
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
        self.reset_eval_scratch();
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
            Scalar::Bytes(bytes) => Ok(WinScalar::Bytes(SharedBytes(Rc::from(bytes.0)))),
            Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
        }
    }
}
