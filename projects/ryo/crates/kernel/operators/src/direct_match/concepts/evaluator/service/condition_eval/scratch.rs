//! Reusable condition-evaluation frame/byte scratch and inline stack-backed value stack.

use super::super::super::types::{EvalBytes, EvalInt, EvalReject, Scalar};
use super::super::scalars;
use super::EvalFrame;
use std::array;
use std::borrow::Cow;
use std::mem;

/// High-water retain capacity for reusable post-order condition-evaluation frames.
pub(super) const EVAL_FRAMES_RETAIN_CAP: usize = 64;
/// High-water retain capacity for reusable LHS/RHS byte transform scratch buffers.
const EVAL_BYTES_RETAIN_CAP: usize = 1_024;
/// Inline stack capacity for compound `Scalar` operand reduction (zero heap alloc for depth <= 8).
const INLINE_VALUES_CAP: usize = 8;

/// Reusable per-file scratch buffers eliminating per-hit `Vec` allocations during condition evaluation.
pub(in super::super) struct CondEvalScratch<'a> {
    /// Reusable post-order frame stack for arbitrary-depth compound expressions.
    pub(super) frames: Vec<EvalFrame<'a>>,
    /// Reusable byte buffer for LHS transforms (`Lower`, `NaturalKey`, `Concat`, `Tuple`).
    pub(super) lhs_bytes: Vec<u8>,
    /// Reusable byte buffer for RHS transforms (`Lower`, `NaturalKey`, `Concat`, `Tuple`).
    pub(super) rhs_bytes: Vec<u8>,
}

impl CondEvalScratch<'_> {
    /// Construct empty condition-evaluation scratch with zero eager heap allocations.
    pub(in super::super) const fn new() -> Self {
        Self {
            frames: Vec::new(),
            lhs_bytes: Vec::new(),
            rhs_bytes: Vec::new(),
        }
    }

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
        self.lhs_bytes.clear();
        if self.lhs_bytes.capacity() > EVAL_BYTES_RETAIN_CAP {
            self.lhs_bytes.shrink_to(EVAL_BYTES_RETAIN_CAP);
        }
        self.rhs_bytes.clear();
        if self.rhs_bytes.capacity() > EVAL_BYTES_RETAIN_CAP {
            self.rhs_bytes.shrink_to(EVAL_BYTES_RETAIN_CAP);
        }
    }
}

/// Inline stack-backed scalar value stack (zero heap alloc for `<= 8` live operands, zero `unsafe`).
pub(super) struct InlineValueStack<'a> {
    /// Fixed inline operand slots initialized with cheap numeric sentinels.
    inline: [Scalar<'a>; INLINE_VALUES_CAP],
    /// Number of live elements in `inline` (`<= INLINE_VALUES_CAP`).
    inline_len: usize,
    /// Overflow operand storage used only when depth exceeds `INLINE_VALUES_CAP`.
    overflow: Vec<Scalar<'a>>,
}

impl<'a> InlineValueStack<'a> {
    /// Construct an empty inline value stack with zero heap allocations.
    #[inline]
    pub(super) fn new() -> Self {
        Self {
            inline: array::from_fn(|_| Scalar::Number(EvalInt(0))),
            inline_len: 0,
            overflow: Vec::new(),
        }
    }

    /// Push one evaluated scalar onto the stack.
    #[inline]
    pub(super) fn push(&mut self, val: Scalar<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len) {
            *slot = val;
            self.inline_len += 1;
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
            .checked_sub(1)
            .ok_or(EvalReject::Undefined)?;
        self.inline_len = prev;
        let slot = self.inline.get_mut(prev).ok_or(EvalReject::Undefined)?;
        Ok(mem::replace(slot, Scalar::Number(EvalInt(0))))
    }

    /// Return the total number of live scalars on the stack.
    #[inline]
    const fn len(&self) -> usize {
        self.inline_len + self.overflow.len()
    }

    /// Encode the trailing `count` scalars into one canonical tuple byte scalar.
    pub(super) fn encode_tuple(&mut self, count: usize) -> Result<Scalar<'static>, EvalReject> {
        let total = self.len();
        let base = total.checked_sub(count).ok_or(EvalReject::Undefined)?;
        let mut buf = Vec::with_capacity(count * 16);
        let inline_take_end = self.inline_len;
        if base < inline_take_end {
            for idx in base..inline_take_end {
                let slot = self.inline.get_mut(idx).ok_or(EvalReject::Undefined)?;
                let val = mem::replace(slot, Scalar::Number(EvalInt(0)));
                scalars::encode_tuple_element_into(&mut buf, val)?;
            }
            self.inline_len = base;
            for val in self.overflow.drain(..) {
                scalars::encode_tuple_element_into(&mut buf, val)?;
            }
        } else {
            let ov_base = base - inline_take_end;
            for val in self.overflow.drain(ov_base..) {
                scalars::encode_tuple_element_into(&mut buf, val)?;
            }
        }
        Ok(Scalar::Bytes(EvalBytes(Cow::Owned(buf))))
    }
}
