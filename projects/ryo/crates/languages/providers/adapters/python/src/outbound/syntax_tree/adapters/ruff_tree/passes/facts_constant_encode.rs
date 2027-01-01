//! Core compile-time Python constant value representation and iterative post-order canonical key encoder.
//!
//! Suppresses key emission with [`EvalFailure::NonEquatableNan`] at the outermost boundary whenever
//! the final evaluated value is `NaN` or a tuple containing any `NaN` scalar at any depth.

use super::super::constants::{CONST_BYTES_PREFIX, CONST_STR_PREFIX};
use super::super::types::{SlicePos, TextScratch};
use super::facts_bigint::{BigInt, ExactFloatInt, FloatVal};
use core::fmt::Write as _;
use std::borrow::Cow;

/// High-water capacity cap for scratch encoding buffers.
const ENCODE_BUF_RETAIN_CAP: usize = 4_096_usize;

/// High-water retained capacity for spillover byte-span stacks.
const SPILL_SPAN_RETAIN_CAP: usize = 64_usize;

/// Inline stack capacity for post-order tuple encoding worklists and span stacks.
const INLINE_ENCODE_CAP: usize = 16_usize;

/// Structured reason why a Python expression does not yield a canonical `ConstantKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EvalFailure {
    /// Expression is not a compile-time constant (variable, call, interpolated f-string, etc.).
    NotConstant,
    /// Final evaluated constant is `NaN` or a tuple containing `NaN` (not equal to itself).
    NonEquatableNan,
    /// Expression raises a Python runtime exception (`ZeroDivisionError`, `OverflowError`, `TypeError`).
    RuntimeError,
    /// Expression exceeds bounded arbitrary-precision arithmetic or string-concatenation limits.
    LimitExceeded,
    /// Expression uses an operator unsupported by compile-time constant evaluation (e.g. `@`).
    Unsupported,
}

/// Borrowed or owned Python `str` value held inside [`ConstVal`].
#[derive(Clone, Debug)]
#[repr(transparent)]
pub(super) struct ConstText<'a>(pub(super) Cow<'a, str>);

/// Borrowed or owned Python `bytes` value held inside [`ConstVal`].
#[derive(Clone, Debug)]
#[repr(transparent)]
pub(super) struct ConstBytes<'a>(pub(super) Cow<'a, [u8]>);

/// IEEE-754 binary64 complex number `(re, im)` (may hold intermediate `NaN` components).
#[derive(Clone, Copy, Debug)]
pub(super) struct ComplexVal {
    /// Real component.
    pub(super) re: FloatVal,
    /// Imaginary component.
    pub(super) im: FloatVal,
}

/// Start index of a Python constant tuple inside a flat [`ConstVal`] arena.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct TuplePos(pub(super) usize);

/// Element count of a Python constant tuple during iterative evaluation or encoding.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct TupleCount(pub(super) usize);

/// Contiguous range `[start..start + len)` of tuple elements in a flat [`ConstVal`] arena.
#[derive(Clone, Copy, Debug)]
pub(super) struct TupleSpan {
    /// Start element index in the tuple arena.
    pub(super) start: TuplePos,
    /// Number of tuple elements.
    pub(super) len: TupleCount,
}

/// Evaluated pure compile-time Python constant value (may hold intermediate `NaN` floats/complex).
pub(super) enum ConstVal<'a> {
    /// Python `None`.
    None,
    /// Python `...` (`Ellipsis`).
    Ellipsis,
    /// Python `str` value (borrowed directly when single-part).
    Str(ConstText<'a>),
    /// Python `bytes` value (borrowed directly when single-part).
    Bytes(ConstBytes<'a>),
    /// Python `int` (and `bool`, since `True == 1` and `False == 0` in Python).
    Int(BigInt),
    /// IEEE-754 `float` (including `+/-inf` and intermediate `NaN`; exact integers collapse on emission).
    Float(FloatVal),
    /// IEEE-754 `complex` (`(real, imag)`, including intermediate `NaN` components).
    Complex(ComplexVal),
    /// Pure constant Python `tuple` backed by a flat evaluation arena.
    Tuple(TupleSpan),
}

/// Logical index or active item count inside an inline-first encoding stack.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct StackPos(usize);

/// Encoded byte slice `[start..end]` inside [`KeyEncoder::buf`].
#[derive(Clone, Copy)]
struct EncodedSpan {
    /// Inclusive start byte offset.
    start: SlicePos,
    /// Exclusive end byte offset.
    end: SlicePos,
}

/// Iterative post-order encoding worklist item for [`encode_constant_key_into`].
#[derive(Clone, Copy)]
enum EncodeWork<'a> {
    /// Encode one [`ConstVal`] and push its canonical string onto the encoded stack.
    Val(&'a ConstVal<'a>),
    /// Pop `count` encoded strings and wrap them in `T(<count>:<len>:<elem>;...)`.
    FinishTuple(TupleCount),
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
    inline_len: StackPos,
    /// Spillover vector used only when depth exceeds [`INLINE_ENCODE_CAP`].
    spill: Vec<EncodeWork<'a>>,
}

impl<'a> EncodeWorkStack<'a> {
    /// Construct an encoding work stack seeded with `root`.
    #[inline]
    const fn new(root: &'a ConstVal<'a>) -> Self {
        Self {
            inline: [EncodeWork::Val(root); INLINE_ENCODE_CAP],
            inline_len: StackPos(1_usize),
            spill: Vec::new(),
        }
    }

    /// Push one encoding work item.
    #[inline]
    fn push(&mut self, item: EncodeWork<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = item;
            self.inline_len = StackPos(self.inline_len.0 + 1_usize);
        } else {
            self.spill.push(item);
        }
    }

    /// Queue tuple completion followed by its elements in reverse order for post-order encoding.
    fn push_tuple_elts(&mut self, elts: &'a [ConstVal<'a>]) {
        self.push(EncodeWork::FinishTuple(TupleCount(elts.len())));
        for elt in elts.iter().rev() {
            self.push(EncodeWork::Val(elt));
        }
    }

    /// Pop the next encoding work item in LIFO order.
    #[inline]
    fn pop(&mut self) -> NextEncodeWork<'a> {
        if let Some(item) = self.spill.pop() {
            return NextEncodeWork::Step(item);
        }
        let Some(prev) = self.inline_len.0.checked_sub(1_usize) else {
            return NextEncodeWork::Done;
        };
        self.inline_len = StackPos(prev);
        match self.inline.get(prev).copied() {
            Some(item) => NextEncodeWork::Step(item),
            None => NextEncodeWork::Done,
        }
    }
}

/// Inline-first byte-span stack avoiding heap allocation for tuples up to [`INLINE_ENCODE_CAP`] active spans.
struct SpanStack {
    /// Fixed-size inline byte-span slots.
    inline: [EncodedSpan; INLINE_ENCODE_CAP],
    /// Active span count in `inline`.
    inline_len: StackPos,
    /// Spillover vector used only when active spans exceed [`INLINE_ENCODE_CAP`].
    spill: Vec<EncodedSpan>,
}

impl SpanStack {
    /// Construct an empty span stack at zero heap cost.
    #[inline]
    const fn new() -> Self {
        let zero_span = EncodedSpan {
            start: SlicePos(0_usize),
            end: SlicePos(0_usize),
        };
        Self {
            inline: [zero_span; INLINE_ENCODE_CAP],
            inline_len: StackPos(0_usize),
            spill: Vec::new(),
        }
    }

    /// Total number of active spans.
    #[inline]
    const fn len(&self) -> StackPos {
        StackPos(self.inline_len.0 + self.spill.len())
    }

    /// Push one encoded byte span.
    #[inline]
    fn push(&mut self, span: EncodedSpan) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = span;
            self.inline_len = StackPos(self.inline_len.0 + 1_usize);
        } else {
            self.spill.push(span);
        }
    }

    /// Read span at logical index `idx` when in bounds.
    #[inline]
    fn get(&self, idx: StackPos) -> Result<EncodedSpan, EvalFailure> {
        if idx.0 < self.inline_len.0 {
            self.inline
                .get(idx.0)
                .copied()
                .ok_or(EvalFailure::NotConstant)
        } else {
            self.spill
                .get(idx.0.saturating_sub(self.inline_len.0))
                .copied()
                .ok_or(EvalFailure::NotConstant)
        }
    }

    /// Truncate stack down to `new_len`, keeping retained spillover capacity bounded.
    #[inline]
    fn truncate(&mut self, new_len: StackPos) {
        if new_len.0 <= self.inline_len.0 {
            self.inline_len = new_len;
            self.spill.clear();
            if self.spill.capacity() > SPILL_SPAN_RETAIN_CAP {
                self.spill.shrink_to(SPILL_SPAN_RETAIN_CAP);
            }
        } else {
            self.spill
                .truncate(new_len.0.saturating_sub(self.inline_len.0));
        }
    }
}

/// Scalar constant key writer pairing one scalar [`ConstVal`] with caller's scratch buffer.
struct ScalarEncoder<'a, 'buf> {
    /// Scalar constant value to encode.
    val: &'a ConstVal<'a>,
    /// Reusable output scratch buffer.
    buf: &'buf mut TextScratch,
}

impl ScalarEncoder<'_, '_> {
    /// Append the canonical key for a real `f64` into `self.buf`, rejecting `NaN` and unifying exact integers.
    fn write_canonical_float(&mut self, val: FloatVal) -> Result<(), EvalFailure> {
        match BigInt::from_exact_f64(val) {
            ExactFloatInt::Nan => Err(EvalFailure::NonEquatableNan),
            ExactFloatInt::Int(int_val) => {
                int_val.write_constant_key(self.buf);
                Ok(())
            }
            ExactFloatInt::NonInt(non_int) => {
                if let Err(err) = write!(self.buf.0, "F:{:016x}", non_int.0.to_bits()) {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
                Ok(())
            }
        }
    }

    /// Encode `self.val` directly into `self.buf` with zero scratch allocations.
    fn encode(&mut self) -> Result<(), EvalFailure> {
        match self.val {
            ConstVal::None => self.buf.0.push('N'),
            ConstVal::Ellipsis => self.buf.0.push('E'),
            ConstVal::Str(text) => {
                self.buf.0.push_str(CONST_STR_PREFIX);
                self.buf.0.push_str(text.0.as_ref());
            }
            ConstVal::Bytes(bytes) => {
                self.buf.0.push_str(CONST_BYTES_PREFIX);
                for byte in bytes.0.as_ref() {
                    if let Err(err) = write!(self.buf.0, "{byte:02x}") {
                        debug_assert!(!err.to_string().is_empty(), "String write never fails");
                    }
                }
            }
            ConstVal::Int(int_val) => int_val.write_constant_key(self.buf),
            ConstVal::Float(flt) => self.write_canonical_float(*flt)?,
            ConstVal::Complex(complex) => {
                if complex.re.0.is_nan() || complex.im.0.is_nan() {
                    return Err(EvalFailure::NonEquatableNan);
                }
                if complex.im.0 == 0.0_f64 {
                    self.write_canonical_float(complex.re)?;
                } else {
                    let re_norm = if complex.re.0 == 0.0_f64 {
                        0.0_f64
                    } else {
                        complex.re.0
                    };
                    if let Err(err) = write!(
                        self.buf.0,
                        "C:{:016x}:{:016x}",
                        re_norm.to_bits(),
                        complex.im.0.to_bits()
                    ) {
                        debug_assert!(!err.to_string().is_empty(), "String write never fails");
                    }
                }
            }
            ConstVal::Tuple(_) => return Err(EvalFailure::NotConstant),
        }
        Ok(())
    }
}

/// Append the canonical key for a scalar [`ConstVal`] directly into `buf` with zero scratch allocations.
pub(super) fn encode_scalar_into(
    val: &ConstVal<'_>,
    buf: &mut TextScratch,
) -> Result<(), EvalFailure> {
    ScalarEncoder { val, buf }.encode()
}

/// Stateful post-order canonical key encoder owning its output and scratch buffers.
struct KeyEncoder<'a> {
    /// Accumulated encoded key bytes (borrowed from caller).
    buf: &'a mut TextScratch,
    /// Reusable scratch buffer for assembling length-prefixed tuple encodings.
    tmp: TextScratch,
    /// Inline-first byte-span stack of encoded sibling items within `buf`.
    spans: SpanStack,
}

impl<'a> KeyEncoder<'a> {
    /// Allocate an encoder borrowing `buf` with inline span stack and lazy tuple scratch.
    const fn new(buf: &'a mut TextScratch) -> Self {
        Self {
            buf,
            tmp: TextScratch(String::new()),
            spans: SpanStack::new(),
        }
    }

    /// Append the canonical key for a scalar [`ConstVal`] and record its byte span.
    fn encode_scalar(&mut self, val: &ConstVal<'_>) -> Result<(), EvalFailure> {
        let start = SlicePos(self.buf.0.len());
        encode_scalar_into(val, self.buf)?;
        self.spans.push(EncodedSpan {
            start,
            end: SlicePos(self.buf.0.len()),
        });
        Ok(())
    }

    /// Fold the top `count` encoded slices in `self.buf` into a length-prefixed `T(...)` slice.
    fn finish_tuple(&mut self, count: TupleCount) -> Result<(), EvalFailure> {
        let total = self.spans.len().0;
        let split = total.checked_sub(count.0).ok_or(EvalFailure::NotConstant)?;
        let base_start = if split < total {
            self.spans.get(StackPos(split))?.start.0
        } else {
            self.buf.0.len()
        };
        self.tmp.0.clear();
        if self.tmp.0.capacity() > ENCODE_BUF_RETAIN_CAP {
            self.tmp.0.shrink_to(ENCODE_BUF_RETAIN_CAP);
        }
        if let Err(err) = write!(self.tmp.0, "T({}:", count.0) {
            debug_assert!(!err.to_string().is_empty(), "String write never fails");
        }
        for idx in split..total {
            let span = self.spans.get(StackPos(idx))?;
            if let Some(slice) = self.buf.0.get(span.start.0..span.end.0)
                && let Err(err) = write!(self.tmp.0, "{}:{slice};", slice.len())
            {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
        }
        self.tmp.0.push(')');
        self.spans.truncate(StackPos(split));
        self.buf.0.truncate(base_start);
        if self.buf.0.capacity() > ENCODE_BUF_RETAIN_CAP {
            self.buf.0.shrink_to(ENCODE_BUF_RETAIN_CAP);
        }
        let new_start = SlicePos(self.buf.0.len());
        self.buf.0.push_str(&self.tmp.0);
        self.spans.push(EncodedSpan {
            start: new_start,
            end: SlicePos(self.buf.0.len()),
        });
        Ok(())
    }
}

/// Iteratively encode a [`ConstVal`] into `out` (zero scratch allocations for scalar constants).
pub(super) fn encode_constant_key_into(
    root: &ConstVal<'_>,
    tuple_arena: &[ConstVal<'_>],
    out: &mut TextScratch,
) -> Result<(), EvalFailure> {
    out.0.clear();
    if !matches!(root, ConstVal::Tuple(_)) {
        return encode_scalar_into(root, out);
    }
    let mut work = EncodeWorkStack::new(root);
    let mut encoder = KeyEncoder::new(out);
    while let NextEncodeWork::Step(step) = work.pop() {
        match step {
            EncodeWork::Val(ConstVal::Tuple(span)) => {
                let end = span.start.0.saturating_add(span.len.0);
                let elts = tuple_arena
                    .get(span.start.0..end)
                    .ok_or(EvalFailure::NotConstant)?;
                work.push_tuple_elts(elts);
            }
            EncodeWork::Val(scalar) => encoder.encode_scalar(scalar)?,
            EncodeWork::FinishTuple(count) => encoder.finish_tuple(count)?,
        }
    }
    if encoder.spans.len().0 != 1_usize {
        return Err(EvalFailure::NotConstant);
    }
    Ok(())
}
