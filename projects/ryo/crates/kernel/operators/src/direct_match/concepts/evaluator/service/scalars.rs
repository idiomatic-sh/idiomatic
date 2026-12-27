//! Pure scalar transforms, tuple encoding, gap scanning, regex match counting, and collection row helpers.

mod expand;

pub(super) use self::expand::{expand_collection_items, push_path_rows};
use super::super::types::{AffixSide, ArithOp, EvalBytes, EvalInt, EvalReject, MatchSlice, Scalar};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::SourceBytes;
use rustc_hash::FxHashSet;
use ryo_language::{Count, Flag, Offset};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::borrow::Cow;
use std::str;

/// Test whether an ASCII byte is present in a 128-bit `[low, high]` bitmask.
#[inline]
const fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
    if byte >= 128 {
        return Flag::Lowered;
    }
    let [low, high] = *mask;
    let word = if byte < 64 { low } else { high };
    if (word & (1_u64 << (byte & 63))) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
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

/// Encode one scalar tuple element directly into a reusable byte buffer.
#[inline]
pub(super) fn encode_tuple_element_into(
    out: &mut Vec<u8>,
    val: Scalar<'_>,
) -> Result<(), EvalReject> {
    match val {
        Scalar::Bytes(bytes_val) => {
            let bytes = bytes_val.0.as_ref();
            let Ok(len) = u32::try_from(bytes.len()) else {
                return Err(EvalReject::Undefined);
            };
            out.push(0x01_u8);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(bytes);
            Ok(())
        }
        Scalar::Number(num) => {
            out.push(0x02_u8);
            out.extend_from_slice(&num.0.to_le_bytes());
            Ok(())
        }
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}

/// Evaluate whether `regex` matches the byte slice `haystack`.
#[inline]
pub(super) fn regex_is_match(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Flag {
    let matched = match regex {
        CompiledRegex::StartsWith(prefix) => haystack.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => haystack.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == haystack.0),
        CompiledRegex::SingleByteClass(mask) => match *haystack.0 {
            [byte] => ascii_mask_contains(mask, byte) == Flag::Raised,
            _ => false,
        },
        CompiledRegex::PrefixAsciiClass(data) => haystack
            .0
            .strip_prefix(data.prefix.as_ref())
            .is_some_and(|rest| {
                rest.len() >= usize::from(data.min_rep)
                    && rest
                        .iter()
                        .all(|&byte| ascii_mask_contains(&data.class, byte) == Flag::Raised)
            }),
        CompiledRegex::AnyAsciiOrWords(data) => {
            haystack
                .0
                .iter()
                .any(|&byte| ascii_mask_contains(&data.mask, byte) == Flag::Raised)
                || data
                    .words
                    .iter()
                    .any(|word| memchr::memmem::find(haystack.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(data) => {
            if haystack.0.len() < data.min_len {
                false
            } else if data.has_first_byte == Flag::Raised
                && let Some(&byte) = haystack.0.first()
                && ascii_mask_contains(&data.first_byte, byte) == Flag::Lowered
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
                && ascii_mask_contains(&data.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                data.regex.is_match(haystack.0) == Flag::Raised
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
            let mut seen: FxHashSet<MatchSlice<'_>> = FxHashSet::default();
            for matched in data.regex.find_slices(haystack.0) {
                seen.extend([MatchSlice(matched)]);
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
            .filter(|&byte| (byte & 0b1100_0000) != 0b1000_0000)
            .count()
    } else {
        bytes.0.len()
    };
    let Ok(num) = i64::try_from(len) else {
        return Err(EvalReject::Undefined);
    };
    Ok(Scalar::Number(EvalInt(num)))
}

/// Reusable UTF-8 lowercase encoding helper writing into caller's byte buffer without per-char allocs.
struct LowerUtf8Buf<'a> {
    /// Destination lowercase UTF-8 byte buffer.
    out: &'a mut Vec<u8>,
    /// Stack scratch buffer for encoding one Unicode scalar.
    utf8_buf: [u8; 4],
}

impl LowerUtf8Buf<'_> {
    /// Appends the Unicode lowercase expansion of one scalar `ch` (at most 3 chars) to `self.out`.
    #[inline]
    fn push_char(&mut self, ch: char) {
        for lc in ch.to_lowercase() {
            self.out
                .extend_from_slice(lc.encode_utf8(&mut self.utf8_buf).as_bytes());
        }
    }
}

/// Write lowercase bytes of `raw` into `out` (ASCII fast path or full Unicode UTF-8 lowering).
fn write_lower_bytes(raw: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(raw.len());
    if raw.is_ascii() {
        out.extend(raw.iter().map(u8::to_ascii_lowercase));
    } else if let Ok(text) = str::from_utf8(raw) {
        let mut buf = LowerUtf8Buf {
            out,
            utf8_buf: [0_u8; 4],
        };
        for ch in text.chars() {
            buf.push_char(ch);
        }
    } else {
        out.extend(raw.iter().map(u8::to_ascii_lowercase));
    }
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
            let mut out = Vec::with_capacity(other.len());
            write_lower_bytes(other.as_ref(), &mut out);
            Scalar::Bytes(EvalBytes(Cow::Owned(out)))
        }
    }
}

/// Lowercase `bytes` borrowing verbatim when already lowercase ASCII or reusing `scratch` (zero per-hit allocs).
pub(super) fn lower_scalar_into<'a>(bytes: EvalBytes<'a>, scratch: &'a mut Vec<u8>) -> Scalar<'a> {
    match bytes.0 {
        Cow::Borrowed(slice) if slice.is_ascii() && !slice.iter().any(u8::is_ascii_uppercase) => {
            Scalar::Bytes(EvalBytes(Cow::Borrowed(slice)))
        }
        Cow::Owned(mut vec) if vec.is_ascii() => {
            vec.make_ascii_lowercase();
            Scalar::Bytes(EvalBytes(Cow::Owned(vec)))
        }
        other @ (Cow::Borrowed(_) | Cow::Owned(_)) => {
            write_lower_bytes(other.as_ref(), scratch);
            Scalar::Bytes(EvalBytes(Cow::Borrowed(scratch.as_slice())))
        }
    }
}

/// Convert a 4-bit nibble into its lowercase ASCII hexadecimal byte.
#[inline]
const fn hex_nibble(nibble: u8) -> u8 {
    let masked = nibble & 0x0f_u8;
    if masked < 10 {
        b'0' + masked
    } else {
        b'a' + (masked - 10)
    }
}

/// Natural-sort key buffer encoding length-prefixed numeric runs into a caller-supplied `Vec<u8>`.
struct NaturalKeyBuf<'a> {
    /// Accumulated natural-sort key bytes.
    out: &'a mut Vec<u8>,
}

impl NaturalKeyBuf<'_> {
    /// Append one contiguous ASCII digit `run` as a length-prefixed natural key segment.
    fn append_digit_run(&mut self, run: &[u8]) -> Result<(), EvalReject> {
        /// Significant digit slice for all-zero runs.
        const ZERO_DIGIT: &[u8] = b"0";
        let lead_zeros = run.iter().take_while(|&&digit| digit == b'0').count();
        let sig = if lead_zeros < run.len() {
            run.get(lead_zeros..).ok_or(EvalReject::Undefined)?
        } else {
            ZERO_DIGIT
        };
        let Ok(len) = u32::try_from(sig.len()) else {
            return Err(EvalReject::Undefined);
        };
        let [b0, b1, b2, b3] = len.to_be_bytes();
        self.out.push(0x01_u8);
        self.out.extend_from_slice(&[
            hex_nibble(b0 >> 4_u8),
            hex_nibble(b0),
            hex_nibble(b1 >> 4_u8),
            hex_nibble(b1),
            hex_nibble(b2 >> 4_u8),
            hex_nibble(b2),
            hex_nibble(b3 >> 4_u8),
            hex_nibble(b3),
        ]);
        self.out.extend_from_slice(sig);
        self.out.push(0x00_u8);
        Ok(())
    }

    /// Encode `raw` into `self.out`.
    fn write_all(&mut self, raw: &[u8]) -> Result<(), EvalReject> {
        let mut idx = 0_usize;
        while idx < raw.len() {
            let Some(rest) = raw.get(idx..) else {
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
                self.append_digit_run(run)?;
                idx += run_len;
            } else {
                self.out.push(byte);
                idx += 1;
            }
        }
        Ok(())
    }
}

/// Encode `bytes` into an owned natural-sort comparison key with length-prefixed numeric runs.
pub(super) fn natural_key_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    let mut out = Vec::with_capacity(bytes.0.len() + 16);
    NaturalKeyBuf { out: &mut out }.write_all(bytes.0)?;
    Ok(Scalar::Bytes(EvalBytes(Cow::Owned(out))))
}

/// Encode `bytes` into reusable `scratch` as a natural-sort key (zero per-hit heap allocations).
pub(super) fn natural_key_scalar_into<'a>(
    bytes: SourceBytes<'_>,
    scratch: &'a mut Vec<u8>,
) -> Result<Scalar<'a>, EvalReject> {
    scratch.clear();
    scratch.reserve(bytes.0.len() + 16);
    NaturalKeyBuf { out: scratch }.write_all(bytes.0)?;
    Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(scratch.as_slice()))))
}

/// Concatenate two byte scalars into one owned byte scalar.
pub(super) fn concat_bytes_scalar(left: &EvalBytes<'_>, right: &EvalBytes<'_>) -> Scalar<'static> {
    let mut joined = Vec::with_capacity(left.0.len() + right.0.len());
    joined.extend_from_slice(left.0.as_ref());
    joined.extend_from_slice(right.0.as_ref());
    Scalar::Bytes(EvalBytes(Cow::Owned(joined)))
}

/// Concatenate two byte scalars into reusable `scratch` (zero per-hit heap allocations).
pub(super) fn concat_bytes_scalar_into<'a>(
    left: &EvalBytes<'_>,
    right: &EvalBytes<'_>,
    scratch: &'a mut Vec<u8>,
) -> Scalar<'a> {
    scratch.clear();
    scratch.reserve(left.0.len() + right.0.len());
    scratch.extend_from_slice(left.0.as_ref());
    scratch.extend_from_slice(right.0.as_ref());
    Scalar::Bytes(EvalBytes(Cow::Borrowed(scratch.as_slice())))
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
