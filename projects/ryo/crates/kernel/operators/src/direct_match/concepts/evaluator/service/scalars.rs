//! Pure scalar transforms, tuple encoding, gap scanning, and regex match counting helpers.

use super::super::schema::{
    AffixSide, ArithOp, EvalByteNeedle, EvalBytes, EvalInt, EvalReject, MatchSlice, Scalar,
};
use super::super::types::{EvalAsciiMaskPair, EvalByteBuf};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, SourceBytes};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{Count, Flag, Offset};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::borrow::Cow;
use std::str;

/// ASCII upper exclusive bound (`128`).
const ASCII_LIMIT: u8 = 128;
/// Midpoint separating low and high 64-bit ASCII bitset words.
const ASCII_HALF: u8 = 64;
/// Bit mask extracting a byte's bit position inside a 64-bit word.
const BYTE_WORD_MASK: u8 = 63;
/// Tag byte prefixing byte-slice elements in canonical tuple encodings.
const TUPLE_BYTES_TAG: u8 = 0x01;
/// Tag byte prefixing signed integer elements in canonical tuple encodings.
const TUPLE_INT_TAG: u8 = 0x02;
/// Lead byte prefixing length-encoded numeric runs in natural-sort keys.
const NAT_KEY_RUN_START: u8 = 0x01;
/// Trailing byte terminating a numeric run in natural-sort keys.
const NAT_KEY_RUN_END: u8 = 0x00;
/// Single ASCII zero byte slice used for all-zero digit runs in natural-sort keys.
const ZERO_DIGIT: &[u8] = &[b'0'];
/// Extra byte capacity reserved when building a natural-sort key.
const NAT_KEY_EXTRA_CAP: usize = 16;
/// Bit mask selecting the top two UTF-8 continuation bits.
const UTF8_CONT_MASK: u8 = 0b1100_0000;
/// Bit pattern matching UTF-8 continuation bytes (`10xxxxxx`).
const UTF8_CONT_BITS: u8 = 0b1000_0000;
/// High-water retain capacity for reusable scalar byte scratch buffers.
const EVAL_BYTE_BUF_RETAIN_CAP: usize = 1_024;
/// Lowercase ASCII hexadecimal digits indexed by 4-bit nibble.
const HEX_DIGITS: [u8; 16] = [
    b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f',
];
/// Bit mask selecting the low 4-bit nibble.
const NIBBLE_MASK: usize = 0x0f;
/// Bit shift extracting the high 4-bit nibble of a byte.
const HIGH_NIBBLE_SHIFT: u8 = 4;

impl EvalAsciiMaskPair {
    /// Test whether an ASCII byte is present in this 128-bit `[low, high]` bitmask.
    #[inline]
    const fn has_byte(self, byte: EvalByteNeedle) -> Flag {
        if byte.0 >= ASCII_LIMIT {
            return Flag::Lowered;
        }
        let [low, high] = self.0;
        let word = if byte.0 < ASCII_HALF { low } else { high };
        if (word & (1_u64 << (byte.0 & BYTE_WORD_MASK))) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

impl EvalByteBuf {
    /// Encode one scalar tuple element directly into `self`.
    #[inline]
    pub(super) fn encode_tuple_element(&mut self, val: Scalar<'_>) -> Result<(), EvalReject> {
        match val {
            Scalar::Bytes(bytes_val) => {
                let bytes = bytes_val.0.as_ref();
                let Ok(len) = u32::try_from(bytes.len()) else {
                    return Err(EvalReject::Undefined);
                };
                self.0.push(TUPLE_BYTES_TAG);
                self.0.extend_from_slice(&len.to_le_bytes());
                self.0.extend_from_slice(bytes);
                Ok(())
            }
            Scalar::Number(num) => {
                self.0.push(TUPLE_INT_TAG);
                self.0.extend_from_slice(&num.0.to_le_bytes());
                Ok(())
            }
            Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
        }
    }

    /// Write lowercase bytes of `raw` into `self` (ASCII fast path or full Unicode UTF-8 lowering).
    fn write_lower_bytes(&mut self, raw: SourceBytes<'_>) {
        self.0.clear();
        if self.0.capacity() > EVAL_BYTE_BUF_RETAIN_CAP {
            self.0.shrink_to(EVAL_BYTE_BUF_RETAIN_CAP);
        }
        self.0.reserve(raw.0.len());
        if raw.0.is_ascii() {
            self.0.extend(raw.0.iter().map(u8::to_ascii_lowercase));
        } else if let Ok(text) = str::from_utf8(raw.0) {
            let mut utf8_buf = [0_u8; 4];
            for lc in text.chars().flat_map(char::to_lowercase) {
                self.0
                    .extend_from_slice(lc.encode_utf8(&mut utf8_buf).as_bytes());
            }
        } else {
            self.0.extend(raw.0.iter().map(u8::to_ascii_lowercase));
        }
    }

    /// Lowercase `bytes` borrowing verbatim when already lowercase ASCII or reusing `self`.
    pub(super) fn lower_scalar_into<'a>(&'a mut self, bytes: EvalBytes<'a>) -> Scalar<'a> {
        match bytes.0 {
            Cow::Borrowed(slice)
                if slice.is_ascii() && !slice.iter().any(u8::is_ascii_uppercase) =>
            {
                Scalar::Bytes(EvalBytes(Cow::Borrowed(slice)))
            }
            Cow::Owned(mut vec) if vec.is_ascii() => {
                vec.make_ascii_lowercase();
                Scalar::Bytes(EvalBytes(Cow::Owned(vec)))
            }
            other @ (Cow::Borrowed(_) | Cow::Owned(_)) => {
                self.write_lower_bytes(SourceBytes(other.as_ref()));
                Scalar::Bytes(EvalBytes(Cow::Borrowed(self.0.as_slice())))
            }
        }
    }

    /// Append one contiguous ASCII digit `run` as a length-prefixed natural key segment.
    fn append_digit_run(&mut self, run: SourceBytes<'_>) -> Result<(), EvalReject> {
        let lead_zeros = run.0.iter().take_while(|&&digit| digit == b'0').count();
        let sig = if lead_zeros < run.0.len() {
            run.0.get(lead_zeros..).ok_or(EvalReject::Undefined)?
        } else {
            ZERO_DIGIT
        };
        let Ok(len) = u32::try_from(sig.len()) else {
            return Err(EvalReject::Undefined);
        };
        let [b0, b1, b2, b3] = len.to_be_bytes();
        self.0.push(NAT_KEY_RUN_START);
        self.0.extend_from_slice(&[
            HEX_DIGITS[usize::from(b0 >> HIGH_NIBBLE_SHIFT) & NIBBLE_MASK],
            HEX_DIGITS[usize::from(b0) & NIBBLE_MASK],
            HEX_DIGITS[usize::from(b1 >> HIGH_NIBBLE_SHIFT) & NIBBLE_MASK],
            HEX_DIGITS[usize::from(b1) & NIBBLE_MASK],
            HEX_DIGITS[usize::from(b2 >> HIGH_NIBBLE_SHIFT) & NIBBLE_MASK],
            HEX_DIGITS[usize::from(b2) & NIBBLE_MASK],
            HEX_DIGITS[usize::from(b3 >> HIGH_NIBBLE_SHIFT) & NIBBLE_MASK],
            HEX_DIGITS[usize::from(b3) & NIBBLE_MASK],
        ]);
        self.0.extend_from_slice(sig);
        self.0.push(NAT_KEY_RUN_END);
        Ok(())
    }

    /// Encode `raw` as a natural-sort key into `self`.
    fn write_natural_key(&mut self, raw: SourceBytes<'_>) -> Result<(), EvalReject> {
        let mut idx = 0_usize;
        while idx < raw.0.len() {
            let Some(rest) = raw.0.get(idx..) else {
                break;
            };
            let Some(&byte) = rest.first() else {
                break;
            };
            if byte.is_ascii_digit() {
                let run_len = rest
                    .iter()
                    .take_while(|digit| digit.is_ascii_digit())
                    .count();
                let run = rest.get(..run_len).ok_or(EvalReject::Undefined)?;
                self.append_digit_run(SourceBytes(run))?;
                idx += run_len;
            } else {
                self.0.push(byte);
                idx += 1;
            }
        }
        Ok(())
    }

    /// Encode `bytes` into reusable `self` as a natural-sort key (zero per-hit heap allocations).
    pub(super) fn natural_key_scalar_into<'a>(
        &'a mut self,
        bytes: SourceBytes<'_>,
    ) -> Result<Scalar<'a>, EvalReject> {
        self.0.clear();
        if self.0.capacity() > EVAL_BYTE_BUF_RETAIN_CAP {
            self.0.shrink_to(EVAL_BYTE_BUF_RETAIN_CAP);
        }
        self.0.reserve(bytes.0.len() + NAT_KEY_EXTRA_CAP);
        self.write_natural_key(bytes)?;
        Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(self.0.as_slice()))))
    }

    /// Concatenate two byte scalars into reusable `self` (zero per-hit heap allocations).
    pub(super) fn concat_bytes_scalar_into<'a>(
        &'a mut self,
        left: &EvalBytes<'_>,
        right: &EvalBytes<'_>,
    ) -> Scalar<'a> {
        self.0.clear();
        if self.0.capacity() > EVAL_BYTE_BUF_RETAIN_CAP {
            self.0.shrink_to(EVAL_BYTE_BUF_RETAIN_CAP);
        }
        self.0.reserve(left.0.len() + right.0.len());
        self.0.extend_from_slice(left.0.as_ref());
        self.0.extend_from_slice(right.0.as_ref());
        Scalar::Bytes(EvalBytes(Cow::Borrowed(self.0.as_slice())))
    }
}

/// Extract contiguous ASCII whitespace immediately preceding `start`.
#[inline]
pub(super) fn leading_gap_scalar(
    src: SourceBytes<'_>,
    start: Offset,
) -> Result<Scalar<'_>, EvalReject> {
    let Ok(hi) = usize::try_from(start.0) else {
        return Err(EvalReject::Undefined);
    };
    let prefix = src.0.get(..hi).ok_or(EvalReject::Undefined)?;
    let mut lo = hi;
    while lo > 0
        && prefix
            .get(lo - 1)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        lo -= 1;
    }
    let gap = prefix.get(lo..hi).ok_or(EvalReject::Undefined)?;
    Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(gap))))
}

/// Extract contiguous ASCII whitespace immediately following `end`.
#[inline]
pub(super) fn trailing_gap_scalar(
    src: SourceBytes<'_>,
    end: Offset,
) -> Result<Scalar<'_>, EvalReject> {
    let Ok(lo) = usize::try_from(end.0) else {
        return Err(EvalReject::Undefined);
    };
    let suffix = src.0.get(lo..).ok_or(EvalReject::Undefined)?;
    let len = suffix
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
        .count();
    let gap = suffix.get(..len).ok_or(EvalReject::Undefined)?;
    Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(gap))))
}

/// Evaluate whether `regex` matches the byte slice `haystack`.
#[inline]
pub(super) fn regex_is_match(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Flag {
    let matched = match regex {
        CompiledRegex::StartsWith(prefix) => haystack.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => haystack.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == haystack.0),
        CompiledRegex::SingleByteClass(mask) => match *haystack.0 {
            [byte] => EvalAsciiMaskPair(*mask).has_byte(EvalByteNeedle(byte)) == Flag::Raised,
            _ => false,
        },
        CompiledRegex::PrefixAsciiClass(data) => haystack
            .0
            .strip_prefix(data.prefix.as_ref())
            .is_some_and(|rest| {
                rest.len() >= usize::from(data.min_rep)
                    && rest.iter().all(|&byte| {
                        EvalAsciiMaskPair(data.class).has_byte(EvalByteNeedle(byte)) == Flag::Raised
                    })
            }),
        CompiledRegex::AnyAsciiOrWords(data) => {
            haystack.0.iter().any(|&byte| {
                EvalAsciiMaskPair(data.mask).has_byte(EvalByteNeedle(byte)) == Flag::Raised
            }) || data
                .words
                .iter()
                .any(|word| memchr::memmem::find(haystack.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(data) => {
            if haystack.0.len() < data.min_len {
                false
            } else if data.has_first_byte == Flag::Raised
                && let Some(&byte) = haystack.0.first()
                && EvalAsciiMaskPair(data.first_byte).has_byte(EvalByteNeedle(byte))
                    == Flag::Lowered
            {
                false
            } else {
                data.prefixes
                    .iter()
                    .any(|prefix| haystack.0.starts_with(prefix))
            }
        }
        CompiledRegex::Full(data) => {
            if haystack.0.len() < data.min_len {
                false
            } else if data.has_first_byte == Flag::Raised
                && let Some(&byte) = haystack.0.first()
                && EvalAsciiMaskPair(data.first_byte).has_byte(EvalByteNeedle(byte))
                    == Flag::Lowered
            {
                false
            } else {
                data.regex.0.is_match(haystack.0)
            }
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` when `expr` is a leaf `MatchValue` containing no child subexpressions.
#[inline]
const fn is_leaf_value(expr: &MatchValue) -> Flag {
    if matches!(
        expr,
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
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Count the number of inline regex slots referenced inside `expr` (zero-alloc on leaves).
pub(super) fn count_expr_regexes(expr: &MatchValue) -> Count {
    if is_leaf_value(expr) == Flag::Raised || matches!(expr, MatchValue::ChildCount(..)) {
        return Count(0);
    }
    let mut total = 0_usize;
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                total += 1;
                stack.push(inner);
            }
            MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner))
            | MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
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
            | MatchValue::Maximum(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            )
            | MatchValue::DistinctCount(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            ) => {}
        }
    }
    Count(total)
}

/// Count distinct non-overlapping matches of `regex` in `haystack`.
#[inline]
pub(super) fn regex_distinct_matches(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Count {
    let total = match regex {
        CompiledRegex::Full(data) => {
            let mut seen: FxHashSet<MatchSlice<'_>> = FxHashSet::with_hasher(FxBuildHasher);
            for matched in data.regex.0.find_iter(haystack.0) {
                seen.extend([MatchSlice(matched.as_bytes())]);
            }
            seen.len()
        }
        CompiledRegex::StartsWith(_)
        | CompiledRegex::EndsWith(_)
        | CompiledRegex::ExactOneOf(_)
        | CompiledRegex::SingleByteClass(_)
        | CompiledRegex::PrefixAsciiClass(_)
        | CompiledRegex::AnyAsciiOrWords(_)
        | CompiledRegex::StartsWithOneOf(_) => {
            usize::from(regex_is_match(regex, haystack) == Flag::Raised)
        }
    };
    Count(total)
}

/// Count the number of `ChildCount` subexpressions inside `expr` (zero-alloc on leaves).
pub(super) fn count_child_counts(expr: &MatchValue) -> Count {
    if is_leaf_value(expr) == Flag::Raised {
        return Count(0);
    }
    if matches!(expr, MatchValue::ChildCount(..)) {
        return Count(1);
    }
    let mut total = 0_usize;
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::ChildCount(..) => total += 1,
            MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner))
            | MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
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
            | MatchValue::Maximum(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            )
            | MatchValue::DistinctCount(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            ) => {}
        }
    }
    Count(total)
}

/// Strip a literal prefix or suffix from `bytes_val`, rejecting with `Mismatch` if absent.
pub(super) fn apply_affix_scalar<'a>(
    bytes_val: EvalBytes<'a>,
    needle: SourceBytes<'_>,
    side: AffixSide,
) -> Result<Scalar<'a>, EvalReject> {
    Ok(Scalar::Bytes(EvalBytes(match bytes_val.0 {
        Cow::Borrowed(slice) => Cow::Borrowed(
            (match side {
                AffixSide::Prefix => slice.strip_prefix(needle.0),
                AffixSide::Suffix => slice.strip_suffix(needle.0),
            })
            .ok_or(EvalReject::Mismatch)?,
        ),
        Cow::Owned(vec) => Cow::Owned(
            (match side {
                AffixSide::Prefix => vec.strip_prefix(needle.0),
                AffixSide::Suffix => vec.strip_suffix(needle.0),
            })
            .ok_or(EvalReject::Mismatch)?
            .to_vec(),
        ),
    })))
}

/// Count Unicode scalar values (falling back to byte length for non-UTF-8) in `bytes`.
pub(super) fn char_len_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    let len = if bytes.0.is_ascii() {
        bytes.0.len()
    } else if let Ok(text) = str::from_utf8(bytes.0) {
        text.bytes()
            .filter(|&byte| (byte & UTF8_CONT_MASK) != UTF8_CONT_BITS)
            .count()
    } else {
        bytes.0.len()
    };
    let Ok(num) = i64::try_from(len) else {
        return Err(EvalReject::Undefined);
    };
    Ok(Scalar::Number(EvalInt(num)))
}

/// Lowercase `bytes` without allocating when already lowercase ASCII or owned ASCII.
pub(super) fn lower_scalar(bytes: EvalBytes<'_>) -> Scalar<'_> {
    match bytes.0 {
        Cow::Borrowed(slice) if slice.is_ascii() && !slice.iter().any(u8::is_ascii_uppercase) => {
            Scalar::Bytes(EvalBytes(Cow::Borrowed(slice)))
        }
        Cow::Owned(mut vec) if vec.is_ascii() => {
            vec.make_ascii_lowercase();
            Scalar::Bytes(EvalBytes(Cow::Owned(vec)))
        }
        other @ (Cow::Borrowed(_) | Cow::Owned(_)) => {
            let mut buf = EvalByteBuf(Vec::with_capacity(other.len()));
            buf.write_lower_bytes(SourceBytes(other.as_ref()));
            Scalar::Bytes(EvalBytes(Cow::Owned(buf.0)))
        }
    }
}

/// Encode `bytes` into an owned natural-sort comparison key with length-prefixed numeric runs.
pub(super) fn natural_key_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    let mut buf = EvalByteBuf(Vec::with_capacity(bytes.0.len() + NAT_KEY_EXTRA_CAP));
    buf.write_natural_key(bytes)?;
    Ok(Scalar::Bytes(EvalBytes(Cow::Owned(buf.0))))
}

/// Concatenate two byte scalars into one owned byte scalar.
pub(super) fn concat_bytes_scalar(left: &EvalBytes<'_>, right: &EvalBytes<'_>) -> Scalar<'static> {
    let mut joined = Vec::with_capacity(left.0.len() + right.0.len());
    joined.extend_from_slice(left.0.as_ref());
    joined.extend_from_slice(right.0.as_ref());
    Scalar::Bytes(EvalBytes(Cow::Owned(joined)))
}

/// Apply checked integer addition or subtraction to `lhs` and `rhs`.
pub(super) fn arith_scalar(
    lhs: EvalInt,
    rhs: EvalInt,
    op: ArithOp,
) -> Result<Scalar<'static>, EvalReject> {
    let out = match op {
        ArithOp::Add => lhs.0.checked_add(rhs.0),
        ArithOp::Sub => lhs.0.checked_sub(rhs.0),
    }
    .ok_or(EvalReject::Undefined)?;
    Ok(Scalar::Number(EvalInt(out)))
}
