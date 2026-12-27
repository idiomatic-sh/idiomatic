//! Iterative post-order canonical key encoder for [`ConstVal`].

use super::super::super::super::types::FactMiss;
use super::super::bigint::{BigInt, ExactFloatInt};
use super::ConstVal;
use core::fmt::Write as _;

/// High-water capacity cap for scratch encoding buffers.
const ENCODE_BUF_RETAIN_CAP: usize = 4_096_usize;

/// High-water capacity cap for the encoded tuple span stack.
const ENCODE_SPANS_RETAIN_CAP: usize = 64_usize;

/// Iterative post-order encoding worklist item for [`encode_constant_key`].
enum EncodeWork<'a> {
    /// Encode one [`ConstVal`] and push its canonical string onto the encoded stack.
    Val(&'a ConstVal<'a>),
    /// Pop `count` encoded strings and wrap them in `T(<count>:<len>:<elem>;...)`.
    FinishTuple(usize),
}

/// Stateful post-order canonical key encoder owning its output and scratch buffers.
struct KeyEncoder {
    /// Accumulated encoded key bytes.
    buf: String,
    /// Reusable scratch buffer for assembling length-prefixed tuple encodings.
    tmp: String,
    /// Byte-span stack of encoded sibling items within `buf`.
    spans: Vec<(usize, usize)>,
}

impl KeyEncoder {
    /// Allocate an encoder with modest initial capacities.
    fn new() -> Self {
        Self {
            buf: String::with_capacity(32_usize),
            tmp: String::with_capacity(32_usize),
            spans: Vec::with_capacity(8_usize),
        }
    }

    /// Append the canonical key for a non-NaN real `f64`, unifying exact integers with `Int`.
    fn write_canonical_float(&mut self, val: f64) -> Result<(), FactMiss> {
        match BigInt::from_exact_f64(val) {
            ExactFloatInt::Nan => Err(FactMiss::Inapplicable),
            ExactFloatInt::Int(int_val) => {
                int_val.write_constant_key(&mut self.buf);
                Ok(())
            }
            ExactFloatInt::NonInt(non_int) => {
                if let Err(err) = write!(self.buf, "F:{:016x}", non_int.to_bits()) {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
                Ok(())
            }
        }
    }

    /// Append the canonical key for a scalar [`ConstVal`] and record its byte span.
    fn encode_scalar(&mut self, val: &ConstVal<'_>) -> Result<(), FactMiss> {
        let start = self.buf.len();
        match val {
            ConstVal::None => self.buf.push('N'),
            ConstVal::Ellipsis => self.buf.push('E'),
            ConstVal::Str(text) => {
                self.buf.push_str("S:");
                self.buf.push_str(text);
            }
            ConstVal::Bytes(bytes) => {
                self.buf.push_str("B:");
                for byte in bytes.as_ref() {
                    if let Err(err) = write!(self.buf, "{byte:02x}") {
                        debug_assert!(!err.to_string().is_empty(), "String write never fails");
                    }
                }
            }
            ConstVal::Int(int_val) => int_val.write_constant_key(&mut self.buf),
            ConstVal::Float(flt) => self.write_canonical_float(*flt)?,
            ConstVal::Complex(re, im) => {
                if re.is_nan() || im.is_nan() {
                    return Err(FactMiss::Inapplicable);
                }
                if *im == 0.0_f64 {
                    self.write_canonical_float(*re)?;
                } else {
                    let re_norm = if *re == 0.0_f64 { 0.0_f64 } else { *re };
                    if let Err(err) = write!(
                        self.buf,
                        "C:{:016x}:{:016x}",
                        re_norm.to_bits(),
                        im.to_bits()
                    ) {
                        debug_assert!(!err.to_string().is_empty(), "String write never fails");
                    }
                }
            }
            ConstVal::Tuple(_) => return Err(FactMiss::Inapplicable),
        }
        self.spans.push((start, self.buf.len()));
        Ok(())
    }

    /// Fold the top `count` encoded slices in `self.buf` into a length-prefixed `T(...)` slice.
    fn finish_tuple(&mut self, count: usize) -> Result<(), FactMiss> {
        let split = self
            .spans
            .len()
            .checked_sub(count)
            .ok_or(FactMiss::Inapplicable)?;
        let base_start = match self.spans.get(split) {
            Some(&(start, _)) => start,
            None => self.buf.len(),
        };
        self.tmp.clear();
        if self.tmp.capacity() > ENCODE_BUF_RETAIN_CAP {
            self.tmp.shrink_to(ENCODE_BUF_RETAIN_CAP);
        }
        if let Err(err) = write!(self.tmp, "T({count}:") {
            debug_assert!(!err.to_string().is_empty(), "String write never fails");
        }
        if let Some(tail) = self.spans.get(split..) {
            for &(start, end) in tail {
                if let Some(slice) = self.buf.get(start..end)
                    && let Err(err) = write!(self.tmp, "{}:{slice};", slice.len())
                {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        self.tmp.push(')');
        self.spans.truncate(split);
        if self.spans.capacity() > ENCODE_SPANS_RETAIN_CAP {
            self.spans.shrink_to(ENCODE_SPANS_RETAIN_CAP);
        }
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

/// Iteratively encode a [`ConstVal`] into an injective, collision-free canonical key string.
pub(super) fn encode_constant_key(root: &ConstVal<'_>) -> Result<String, FactMiss> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(EncodeWork::Val(root));
    let mut encoder = KeyEncoder::new();
    while let Some(step) = work.pop() {
        match step {
            EncodeWork::Val(ConstVal::Tuple(elts)) => {
                work.push(EncodeWork::FinishTuple(elts.len()));
                work.extend(elts.iter().rev().map(EncodeWork::Val));
            }
            EncodeWork::Val(scalar) => encoder.encode_scalar(scalar)?,
            EncodeWork::FinishTuple(count) => encoder.finish_tuple(count)?,
        }
    }
    if encoder.spans.len() != 1_usize {
        return Err(FactMiss::Inapplicable);
    }
    Ok(encoder.buf)
}
