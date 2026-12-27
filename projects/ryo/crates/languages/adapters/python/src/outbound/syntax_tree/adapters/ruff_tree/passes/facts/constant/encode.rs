//! Iterative post-order canonical key encoder for [`ConstVal`].
//!
//! Suppresses key emission with [`EvalFailure::NonEquatableNan`] at the outermost boundary whenever
//! the final evaluated value is `NaN` or a tuple containing any `NaN` scalar at any depth.

use super::super::bigint::{BigInt, ExactFloatInt};
use super::{ConstVal, EvalFailure};
use core::fmt::Write as _;

/// High-water capacity cap for scratch encoding buffers.
const ENCODE_BUF_RETAIN_CAP: usize = 4_096_usize;

/// Inline stack capacity for post-order tuple encoding worklists and span stacks.
const INLINE_ENCODE_CAP: usize = 16;

/// Iterative post-order encoding worklist item for [`encode_constant_key_into`].
#[derive(Clone, Copy)]
enum EncodeWork<'a> {
    /// Encode one [`ConstVal`] and push its canonical string onto the encoded stack.
    Val(&'a ConstVal<'a>),
    /// Pop `count` encoded strings and wrap them in `T(<count>:<len>:<elem>;...)`.
    FinishTuple(usize),
}

/// Closed pop outcome for [`EncodeWorkStack`].
enum NextEncodeWork<'a> {
    /// Worklist is exhausted.
    Done,
    /// Next encoding step.
    Step(EncodeWork<'a>),
}

/// Inline-first post-order work stack avoiding heap allocation for shallow tuples.
struct EncodeWorkStack<'a> {
    /// Fixed-size inline stack slots.
    inline: [EncodeWork<'a>; INLINE_ENCODE_CAP],
    /// Active item count in `inline`.
    inline_len: usize,
    /// Spillover vector used only when depth exceeds [`INLINE_ENCODE_CAP`].
    spill: Vec<EncodeWork<'a>>,
}

impl<'a> EncodeWorkStack<'a> {
    /// Construct an encoding work stack seeded with `root`.
    #[inline]
    const fn new(root: &'a ConstVal<'a>) -> Self {
        Self {
            inline: [EncodeWork::Val(root); INLINE_ENCODE_CAP],
            inline_len: 1_usize,
            spill: Vec::new(),
        }
    }

    /// Push one encoding work item.
    #[inline]
    fn push(&mut self, item: EncodeWork<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len) {
            *slot = item;
            self.inline_len += 1_usize;
        } else {
            self.spill.push(item);
        }
    }

    /// Pop the next encoding work item in LIFO order.
    #[inline]
    fn pop(&mut self) -> NextEncodeWork<'a> {
        if let Some(item) = self.spill.pop() {
            return NextEncodeWork::Step(item);
        }
        let Some(prev) = self.inline_len.checked_sub(1_usize) else {
            return NextEncodeWork::Done;
        };
        self.inline_len = prev;
        match self.inline.get(prev).copied() {
            Some(item) => NextEncodeWork::Step(item),
            None => NextEncodeWork::Done,
        }
    }
}

/// Inline-first byte-span stack avoiding heap allocation for tuples up to [`INLINE_ENCODE_CAP`] active spans.
struct SpanStack {
    /// Fixed-size inline `(start, end)` byte-span slots.
    inline: [(usize, usize); INLINE_ENCODE_CAP],
    /// Active span count in `inline`.
    inline_len: usize,
    /// Spillover vector used only when active spans exceed [`INLINE_ENCODE_CAP`].
    spill: Vec<(usize, usize)>,
}

impl SpanStack {
    /// Construct an empty span stack at zero heap cost.
    #[inline]
    const fn new() -> Self {
        Self {
            inline: [(0_usize, 0_usize); INLINE_ENCODE_CAP],
            inline_len: 0_usize,
            spill: Vec::new(),
        }
    }

    /// Total number of active spans.
    #[inline]
    const fn len(&self) -> usize {
        self.inline_len + self.spill.len()
    }

    /// Push one `(start, end)` span.
    #[inline]
    fn push(&mut self, span: (usize, usize)) {
        if let Some(slot) = self.inline.get_mut(self.inline_len) {
            *slot = span;
            self.inline_len += 1_usize;
        } else {
            self.spill.push(span);
        }
    }

    /// Read span at logical index `idx` when in bounds.
    #[inline]
    fn get(&self, idx: usize) -> Result<(usize, usize), EvalFailure> {
        if idx < self.inline_len {
            self.inline
                .get(idx)
                .copied()
                .ok_or(EvalFailure::NotConstant)
        } else {
            self.spill
                .get(idx.saturating_sub(self.inline_len))
                .copied()
                .ok_or(EvalFailure::NotConstant)
        }
    }

    /// Truncate stack down to `new_len`.
    #[inline]
    fn truncate(&mut self, new_len: usize) {
        if new_len <= self.inline_len {
            self.inline_len = new_len;
            self.spill.clear();
        } else {
            self.spill.truncate(new_len.saturating_sub(self.inline_len));
        }
    }
}

/// Append the canonical key for a real `f64` into `buf`, rejecting `NaN` and unifying exact integers.
fn write_canonical_float_to(val: f64, buf: &mut String) -> Result<(), EvalFailure> {
    match BigInt::from_exact_f64(val) {
        ExactFloatInt::Nan => Err(EvalFailure::NonEquatableNan),
        ExactFloatInt::Int(int_val) => {
            int_val.write_constant_key(buf);
            Ok(())
        }
        ExactFloatInt::NonInt(non_int) => {
            if let Err(err) = write!(buf, "F:{:016x}", non_int.to_bits()) {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
            Ok(())
        }
    }
}

/// Append the canonical key for a scalar [`ConstVal`] directly into `buf` with zero scratch allocations.
pub(super) fn encode_scalar_into(val: &ConstVal<'_>, buf: &mut String) -> Result<(), EvalFailure> {
    match val {
        ConstVal::None => buf.push('N'),
        ConstVal::Ellipsis => buf.push('E'),
        ConstVal::Str(text) => {
            buf.push_str("S:");
            buf.push_str(text);
        }
        ConstVal::Bytes(bytes) => {
            buf.push_str("B:");
            for byte in bytes.as_ref() {
                if let Err(err) = write!(buf, "{byte:02x}") {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        ConstVal::Int(int_val) => int_val.write_constant_key(buf),
        ConstVal::Float(flt) => write_canonical_float_to(*flt, buf)?,
        ConstVal::Complex(re, im) => {
            if re.is_nan() || im.is_nan() {
                return Err(EvalFailure::NonEquatableNan);
            }
            if *im == 0.0_f64 {
                write_canonical_float_to(*re, buf)?;
            } else {
                let re_norm = if *re == 0.0_f64 { 0.0_f64 } else { *re };
                if let Err(err) = write!(buf, "C:{:016x}:{:016x}", re_norm.to_bits(), im.to_bits())
                {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        ConstVal::Tuple(_) => return Err(EvalFailure::NotConstant),
    }
    Ok(())
}

/// Stateful post-order canonical key encoder owning its output and scratch buffers.
struct KeyEncoder<'a> {
    /// Accumulated encoded key bytes (borrowed from caller).
    buf: &'a mut String,
    /// Reusable scratch buffer for assembling length-prefixed tuple encodings.
    tmp: String,
    /// Inline-first byte-span stack of encoded sibling items within `buf`.
    spans: SpanStack,
}

impl<'a> KeyEncoder<'a> {
    /// Allocate an encoder borrowing `buf` with inline span stack and lazy tuple scratch.
    const fn new(buf: &'a mut String) -> Self {
        Self {
            buf,
            tmp: String::new(),
            spans: SpanStack::new(),
        }
    }

    /// Append the canonical key for a scalar [`ConstVal`] and record its byte span.
    fn encode_scalar(&mut self, val: &ConstVal<'_>) -> Result<(), EvalFailure> {
        let start = self.buf.len();
        encode_scalar_into(val, self.buf)?;
        self.spans.push((start, self.buf.len()));
        Ok(())
    }

    /// Fold the top `count` encoded slices in `self.buf` into a length-prefixed `T(...)` slice.
    fn finish_tuple(&mut self, count: usize) -> Result<(), EvalFailure> {
        let total = self.spans.len();
        let split = total.checked_sub(count).ok_or(EvalFailure::NotConstant)?;
        let base_start = if split < total {
            self.spans.get(split)?.0
        } else {
            self.buf.len()
        };
        self.tmp.clear();
        if self.tmp.capacity() > ENCODE_BUF_RETAIN_CAP {
            self.tmp.shrink_to(ENCODE_BUF_RETAIN_CAP);
        }
        if let Err(err) = write!(self.tmp, "T({count}:") {
            debug_assert!(!err.to_string().is_empty(), "String write never fails");
        }
        for idx in split..total {
            let (start, end) = self.spans.get(idx)?;
            if let Some(slice) = self.buf.get(start..end)
                && let Err(err) = write!(self.tmp, "{}:{slice};", slice.len())
            {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
        }
        self.tmp.push(')');
        self.spans.truncate(split);
        self.buf.truncate(base_start);
        if self.buf.capacity() > ENCODE_BUF_RETAIN_CAP {
            self.buf.shrink_to(ENCODE_BUF_RETAIN_CAP);
        }
        let new_start = self.buf.len();
        self.buf.push_str(&self.tmp);
        self.spans.push((new_start, self.buf.len()));
        Ok(())
    }
}

/// Iteratively encode a [`ConstVal`] into `out` (zero scratch allocations for scalar constants).
pub(super) fn encode_constant_key_into(
    root: &ConstVal<'_>,
    out: &mut String,
) -> Result<(), EvalFailure> {
    out.clear();
    if !matches!(root, ConstVal::Tuple(_)) {
        return encode_scalar_into(root, out);
    }
    let mut work = EncodeWorkStack::new(root);
    let mut encoder = KeyEncoder::new(out);
    while let NextEncodeWork::Step(step) = work.pop() {
        match step {
            EncodeWork::Val(ConstVal::Tuple(elts)) => {
                work.push(EncodeWork::FinishTuple(elts.len()));
                for elt in elts.iter().rev() {
                    work.push(EncodeWork::Val(elt));
                }
            }
            EncodeWork::Val(scalar) => encoder.encode_scalar(scalar)?,
            EncodeWork::FinishTuple(count) => encoder.finish_tuple(count)?,
        }
    }
    if encoder.spans.len() != 1_usize {
        return Err(EvalFailure::NotConstant);
    }
    Ok(())
}
