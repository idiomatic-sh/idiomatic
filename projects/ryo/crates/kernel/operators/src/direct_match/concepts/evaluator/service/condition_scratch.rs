//! Reusable condition-evaluation frame/byte scratch and inline stack-backed value stack.

use super::super::schema::{EvalBytes, EvalInt, EvalReject, InlineStackLen, Scalar, TupleArity};
use super::super::types::{CondEvalScratch, EvalByteBuf, InlineValueStack};
use std::array;
use std::borrow::Cow;
use std::mem;

/// High-water retain capacity for reusable post-order condition-evaluation frames.
pub(super) const EVAL_FRAMES_RETAIN_CAP: usize = 64;
/// High-water retain capacity for reusable LHS/RHS byte transform scratch buffers.
const EVAL_BYTES_RETAIN_CAP: usize = 1_024;
/// Initial byte capacity multiplier per tuple element during canonical tuple encoding.
const TUPLE_BYTES_PER_ITEM: usize = 16;

/// Construct an empty inline value stack with zero heap allocations.
#[inline]
pub(super) fn empty_inline_stack<'a>() -> InlineValueStack<'a> {
    InlineValueStack {
        inline: array::from_fn(|_| Scalar::Number(EvalInt(0))),
        inline_len: InlineStackLen(0),
        overflow: Vec::new(),
    }
}

impl CondEvalScratch<'_> {
    /// Reset `frames` and cap oversized capacity.
    #[inline]
    pub(super) fn reset_frames(&mut self) {
        self.frames.clear();
        if self.frames.capacity() > EVAL_FRAMES_RETAIN_CAP {
            self.frames.shrink_to(EVAL_FRAMES_RETAIN_CAP);
        }
    }

    /// Reset `lhs_bytes` and `rhs_bytes` and cap oversized capacities.
    #[inline]
    pub(super) fn reset_bytes(&mut self) {
        self.lhs_bytes.0.clear();
        if self.lhs_bytes.0.capacity() > EVAL_BYTES_RETAIN_CAP {
            self.lhs_bytes.0.shrink_to(EVAL_BYTES_RETAIN_CAP);
        }
        self.rhs_bytes.0.clear();
        if self.rhs_bytes.0.capacity() > EVAL_BYTES_RETAIN_CAP {
            self.rhs_bytes.0.shrink_to(EVAL_BYTES_RETAIN_CAP);
        }
    }
}

impl<'a> InlineValueStack<'a> {
    /// Push one evaluated scalar onto the stack.
    #[inline]
    pub(super) fn push(&mut self, val: Scalar<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = val;
            self.inline_len.0 += 1;
        } else {
            self.overflow.push(val);
        }
    }

    /// Pop the top evaluated scalar from the stack.
    #[inline]
    pub(super) fn pop(&mut self) -> Result<Scalar<'a>, EvalReject> {
        if let Some(val) = self.overflow.pop() {
            return Ok(val);
        }
        let prev = self
            .inline_len
            .0
            .checked_sub(1)
            .ok_or(EvalReject::Undefined)?;
        self.inline_len = InlineStackLen(prev);
        let slot = self.inline.get_mut(prev).ok_or(EvalReject::Undefined)?;
        Ok(mem::replace(slot, Scalar::Number(EvalInt(0))))
    }

    /// Encode the trailing `count` scalars into one canonical tuple byte scalar.
    pub(super) fn encode_tuple(
        &mut self,
        count: TupleArity,
    ) -> Result<Scalar<'static>, EvalReject> {
        let total = self.inline_len.0 + self.overflow.len();
        let base = total.checked_sub(count.0).ok_or(EvalReject::Undefined)?;
        let mut buf = EvalByteBuf(Vec::with_capacity(count.0 * TUPLE_BYTES_PER_ITEM));
        let inline_take_end = self.inline_len.0;
        if base < inline_take_end {
            for idx in base..inline_take_end {
                let slot = self.inline.get_mut(idx).ok_or(EvalReject::Undefined)?;
                let val = mem::replace(slot, Scalar::Number(EvalInt(0)));
                buf.encode_tuple_element(val)?;
            }
            self.inline_len = InlineStackLen(base);
            for val in self.overflow.drain(..) {
                buf.encode_tuple_element(val)?;
            }
        } else {
            let ov_base = base - inline_take_end;
            for val in self.overflow.drain(ov_base..) {
                buf.encode_tuple_element(val)?;
            }
        }
        Ok(Scalar::Bytes(EvalBytes(Cow::Owned(buf.0))))
    }
}
