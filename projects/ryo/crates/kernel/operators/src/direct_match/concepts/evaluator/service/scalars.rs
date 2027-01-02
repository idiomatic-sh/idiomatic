//! Pure scalar transforms, zero-alloc scratch-buffer ops, gap scanning, and `MatchValue` walkers.

use super::super::schema::{
    AffixSide, ArithOp, EvalByteNeedle, EvalBytes, EvalInt, EvalReject, IdxRange, MatchSlice,
    Scalar, StackVal,
};
use super::super::types::{EvalAsciiMaskPair, EvalByteBuf};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, SourceBytes};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{Count, Flag, Offset};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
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
/// Extra byte capacity reserved when building a natural-sort key.
const NAT_KEY_EXTRA_CAP: usize = 16;
/// Bit mask selecting the top two UTF-8 continuation bits.
const UTF8_CONT_MASK: u8 = 0b1100_0000;
/// Bit pattern matching UTF-8 continuation bytes (`10xxxxxx`).
const UTF8_CONT_BITS: u8 = 0b1000_0000;
/// Bit mask selecting the low 4-bit nibble.
const NIBBLE_MASK: u8 = 0x0f;
/// Bit shift extracting the high 4-bit nibble of a byte.
const HIGH_NIBBLE_SHIFT: u8 = 4;
/// Decimal base separating `0..=9` from `a..=f` hexadecimal nibbles.
const HEX_DECIMAL_LIMIT: u8 = 10;

/// Return `Flag::Raised` when `expr` is a leaf `MatchValue` without nested subexpressions.
#[inline]
pub(super) const fn is_non_window_leaf(expr: &MatchValue) -> Flag {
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
            | MatchValue::ChildCount(..)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Push non-window compound child `MatchValue` subexpressions onto `stack` in reverse preorder.
#[inline]
pub(super) fn push_compound_children<'a>(cur: &'a MatchValue, stack: &mut Vec<&'a MatchValue>) {
    match cur {
        MatchValue::StripPrefix(inner, _)
        | MatchValue::StripSuffix(inner, _)
        | MatchValue::Lower(inner)
        | MatchValue::NaturalKey(inner)
        | MatchValue::CharLen(inner)
        | MatchValue::CountMatches(inner, _)
        | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
        MatchValue::Tuple(items) => stack.extend(items.iter().rev()),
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
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_) => {}
    }
}

/// Push all child `MatchValue` subexpressions (including window and file-stream interiors) onto `stack`.
#[inline]
pub(super) fn push_all_value_children<'a>(cur: &'a MatchValue, stack: &mut Vec<&'a MatchValue>) {
    match cur {
        MatchValue::Maximum(Series::Value(inner))
        | MatchValue::DistinctCount(Series::Value(inner))
        | MatchValue::FirstInFile(inner)
        | MatchValue::PrevInFile(inner)
        | MatchValue::PriorCountInFile(inner)
        | MatchValue::CountInFile(inner) => stack.push(inner),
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
        | MatchValue::StripPrefix(..)
        | MatchValue::StripSuffix(..)
        | MatchValue::Concat(..)
        | MatchValue::Lower(_)
        | MatchValue::NaturalKey(_)
        | MatchValue::CharLen(_)
        | MatchValue::CountMatches(..)
        | MatchValue::DistinctMatches(..)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..)
        | MatchValue::Maximum(
            Series::Start(_) | Series::Column(..) | Series::Difference(..) | Series::PriorMax(..),
        )
        | MatchValue::DistinctCount(
            Series::Start(_) | Series::Column(..) | Series::Difference(..) | Series::PriorMax(..),
        )
        | MatchValue::Add(..)
        | MatchValue::Subtract(..) => push_compound_children(cur, stack),
    }
}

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

/// Measure `(leading_zeros, total_digits)` at the start of `slice`.
#[inline]
fn digit_run_bounds(slice: SourceBytes<'_>) -> IdxRange {
    let run_len = slice
        .0
        .iter()
        .take_while(|digit| digit.is_ascii_digit())
        .count();
    let lead_zeros = match slice.0.get(..run_len) {
        Some(run) => run.iter().take_while(|&&digit| digit == b'0').count(),
        None => 0,
    };
    IdxRange {
        start: Count(lead_zeros),
        end: Count(run_len),
    }
}

impl EvalByteBuf {
    /// Resolve a `StackVal` byte slice view against `self`.
    #[inline]
    pub(super) fn slice_val<'a>(
        &'a self,
        val: StackVal<'a>,
    ) -> Result<SourceBytes<'a>, EvalReject> {
        match val {
            StackVal::Borrowed(bytes) => Ok(SourceBytes(bytes.0)),
            StackVal::Scratch(range) => self
                .0
                .get(range.start.0..range.end.0)
                .map(SourceBytes)
                .ok_or(EvalReject::Undefined),
            StackVal::Number(_) | StackVal::Expression(_) | StackVal::Float(..) => {
                Err(EvalReject::Undefined)
            }
        }
    }

    /// Append the byte payload of `val` onto the end of `self`.
    fn append_val_bytes(&mut self, val: StackVal<'_>) -> Result<(), EvalReject> {
        match val {
            StackVal::Borrowed(bytes) => {
                self.0.extend_from_slice(bytes.0);
                Ok(())
            }
            StackVal::Scratch(range) => {
                if range.start.0 > range.end.0 || range.end.0 > self.0.len() {
                    return Err(EvalReject::Undefined);
                }
                self.0.extend_from_within(range.start.0..range.end.0);
                Ok(())
            }
            StackVal::Number(_) | StackVal::Expression(_) | StackVal::Float(..) => {
                Err(EvalReject::Undefined)
            }
        }
    }

    /// Encode one `StackVal` tuple element directly onto the end of `self`.
    pub(super) fn encode_tuple_val(&mut self, val: StackVal<'_>) -> Result<(), EvalReject> {
        if let StackVal::Number(num) = val {
            self.0.push(TUPLE_INT_TAG);
            self.0.extend_from_slice(&num.0.to_le_bytes());
            return Ok(());
        }
        let byte_len = self.slice_val(val)?.0.len();
        let Ok(len) = u32::try_from(byte_len) else {
            return Err(EvalReject::Undefined);
        };
        self.0.push(TUPLE_BYTES_TAG);
        self.0.extend_from_slice(&len.to_le_bytes());
        self.append_val_bytes(val)
    }

    /// Append the lowercase UTF-8 encoding of the leading valid codepoint in `raw`, returning bytes consumed.
    fn push_lower_utf8_char(&mut self, raw: SourceBytes<'_>) -> Count {
        let mut utf8_buf = [0_u8; 4];
        let valid = match str::from_utf8(raw.0) {
            Ok(text) => text,
            Err(err) => {
                let prefix_len = err.valid_up_to();
                let Some(head) = raw.0.get(..prefix_len) else {
                    return Count(0);
                };
                let Ok(text) = str::from_utf8(head) else {
                    return Count(0);
                };
                text
            }
        };
        if let Some(ch) = valid.chars().next() {
            for lc in char::to_lowercase(ch) {
                self.0
                    .extend_from_slice(lc.encode_utf8(&mut utf8_buf).as_bytes());
            }
            return Count(ch.len_utf8());
        }
        Count(0)
    }

    /// Lowercase `val` with zero heap allocation (borrowing verbatim or mutating scratch in place).
    pub(super) fn lower_val<'a>(&mut self, val: StackVal<'a>) -> Result<StackVal<'a>, EvalReject> {
        match val {
            StackVal::Borrowed(bytes) => {
                if bytes.0.is_ascii() && !bytes.0.iter().any(u8::is_ascii_uppercase) {
                    return Ok(StackVal::Borrowed(bytes));
                }
                let start = self.0.len();
                self.0.reserve(bytes.0.len());
                if bytes.0.is_ascii() {
                    self.0.extend(bytes.0.iter().map(u8::to_ascii_lowercase));
                } else if let Ok(text) = str::from_utf8(bytes.0) {
                    let mut utf8_buf = [0_u8; 4];
                    for lc in text.chars().flat_map(char::to_lowercase) {
                        self.0
                            .extend_from_slice(lc.encode_utf8(&mut utf8_buf).as_bytes());
                    }
                } else {
                    self.0.extend(bytes.0.iter().map(u8::to_ascii_lowercase));
                }
                Ok(StackVal::Scratch(IdxRange {
                    start: Count(start),
                    end: Count(self.0.len()),
                }))
            }
            StackVal::Scratch(range) => {
                let slice = self
                    .0
                    .get(range.start.0..range.end.0)
                    .ok_or(EvalReject::Undefined)?;
                if slice.is_ascii() || str::from_utf8(slice).is_err() {
                    if let Some(mut_slice) = self.0.get_mut(range.start.0..range.end.0) {
                        mut_slice.make_ascii_lowercase();
                    }
                    return Ok(StackVal::Scratch(range));
                }
                let new_start = self.0.len();
                self.0.reserve(range.end.0 - range.start.0);
                let mut pos = range.start.0;
                while pos < range.end.0 {
                    let Some(tail) = self.0.get(pos..range.end.0) else {
                        break;
                    };
                    let mut chunk = [0_u8; 4];
                    let take = tail.len().min(4);
                    if let Some(dst) = chunk.get_mut(..take)
                        && let Some(src) = tail.get(..take)
                    {
                        dst.copy_from_slice(src);
                    }
                    let adv = self.push_lower_utf8_char(SourceBytes(
                        chunk.get(..take).ok_or(EvalReject::Undefined)?,
                    ));
                    if adv.0 == 0 {
                        break;
                    }
                    pos += adv.0;
                }
                Ok(StackVal::Scratch(IdxRange {
                    start: Count(new_start),
                    end: Count(self.0.len()),
                }))
            }
            StackVal::Number(_) | StackVal::Expression(_) | StackVal::Float(..) => {
                Err(EvalReject::Undefined)
            }
        }
    }

    /// Append the length-prefixed natural-key header for `sig_len` significant digits.
    fn push_digit_run_header(&mut self, sig_len: Count) -> Result<(), EvalReject> {
        let Ok(len) = u32::try_from(sig_len.0) else {
            return Err(EvalReject::Undefined);
        };
        let [b0, b1, b2, b3] = len.to_be_bytes();
        self.0.push(NAT_KEY_RUN_START);
        for nibble in [
            b0 >> HIGH_NIBBLE_SHIFT,
            b0 & NIBBLE_MASK,
            b1 >> HIGH_NIBBLE_SHIFT,
            b1 & NIBBLE_MASK,
            b2 >> HIGH_NIBBLE_SHIFT,
            b2 & NIBBLE_MASK,
            b3 >> HIGH_NIBBLE_SHIFT,
            b3 & NIBBLE_MASK,
        ] {
            let hex = if nibble < HEX_DECIMAL_LIMIT {
                b'0' + nibble
            } else {
                b'a' + (nibble - HEX_DECIMAL_LIMIT)
            };
            self.0.push(hex);
        }
        Ok(())
    }

    /// Encode `val` as a natural-sort key in `self` with zero heap allocation.
    pub(super) fn natural_key_val<'a>(
        &mut self,
        val: StackVal<'a>,
    ) -> Result<StackVal<'a>, EvalReject> {
        let new_start = self.0.len();
        match val {
            StackVal::Borrowed(bytes) => {
                self.0.reserve(bytes.0.len() + NAT_KEY_EXTRA_CAP);
                let mut idx = 0_usize;
                while let Some(rest) = bytes.0.get(idx..)
                    && let Some(&byte) = rest.first()
                {
                    if byte.is_ascii_digit() {
                        let bounds = digit_run_bounds(SourceBytes(rest));
                        if bounds.start.0 < bounds.end.0 {
                            let sig = rest
                                .get(bounds.start.0..bounds.end.0)
                                .ok_or(EvalReject::Undefined)?;
                            self.push_digit_run_header(Count(sig.len()))?;
                            self.0.extend_from_slice(sig);
                        } else {
                            self.push_digit_run_header(Count(1))?;
                            self.0.push(b'0');
                        }
                        self.0.push(NAT_KEY_RUN_END);
                        idx += bounds.end.0;
                    } else {
                        self.0.push(byte);
                        idx += 1;
                    }
                }
            }
            StackVal::Scratch(range) => {
                if range.start.0 > range.end.0 || range.end.0 > self.0.len() {
                    return Err(EvalReject::Undefined);
                }
                self.0
                    .reserve((range.end.0 - range.start.0) + NAT_KEY_EXTRA_CAP);
                let mut idx = range.start.0;
                while idx < range.end.0 {
                    let Some(&byte) = self.0.get(idx) else {
                        break;
                    };
                    if byte.is_ascii_digit() {
                        let tail = self.0.get(idx..range.end.0).ok_or(EvalReject::Undefined)?;
                        let bounds = digit_run_bounds(SourceBytes(tail));
                        if bounds.start.0 < bounds.end.0 {
                            self.push_digit_run_header(Count(bounds.end.0 - bounds.start.0))?;
                            self.0
                                .extend_from_within((idx + bounds.start.0)..(idx + bounds.end.0));
                        } else {
                            self.push_digit_run_header(Count(1))?;
                            self.0.push(b'0');
                        }
                        self.0.push(NAT_KEY_RUN_END);
                        idx += bounds.end.0;
                    } else {
                        self.0.push(byte);
                        idx += 1;
                    }
                }
            }
            StackVal::Number(_) | StackVal::Expression(_) | StackVal::Float(..) => {
                return Err(EvalReject::Undefined);
            }
        }
        Ok(StackVal::Scratch(IdxRange {
            start: Count(new_start),
            end: Count(self.0.len()),
        }))
    }

    /// Concatenate two byte `StackVal`s into `self` with zero heap allocation.
    pub(super) fn concat_vals<'a>(
        &mut self,
        left: StackVal<'a>,
        right: StackVal<'a>,
    ) -> Result<StackVal<'a>, EvalReject> {
        let start = self.0.len();
        self.append_val_bytes(left)?;
        self.append_val_bytes(right)?;
        Ok(StackVal::Scratch(IdxRange {
            start: Count(start),
            end: Count(self.0.len()),
        }))
    }

    /// Strip a literal prefix or suffix from `val` with zero copy or allocation.
    pub(super) fn strip_affix_val<'a>(
        &self,
        val: StackVal<'a>,
        needle: SourceBytes<'_>,
        side: AffixSide,
    ) -> Result<StackVal<'a>, EvalReject> {
        match val {
            StackVal::Borrowed(bytes) => {
                let rest = match side {
                    AffixSide::Prefix => bytes.0.strip_prefix(needle.0),
                    AffixSide::Suffix => bytes.0.strip_suffix(needle.0),
                }
                .ok_or(EvalReject::Mismatch)?;
                Ok(StackVal::Borrowed(EvalBytes(rest)))
            }
            StackVal::Scratch(range) => {
                let slice = self
                    .0
                    .get(range.start.0..range.end.0)
                    .ok_or(EvalReject::Undefined)?;
                let trimmed = match side {
                    AffixSide::Prefix if slice.starts_with(needle.0) => IdxRange {
                        start: Count(range.start.0 + needle.0.len()),
                        end: range.end,
                    },
                    AffixSide::Suffix if slice.ends_with(needle.0) => IdxRange {
                        start: range.start,
                        end: Count(range.end.0 - needle.0.len()),
                    },
                    AffixSide::Prefix | AffixSide::Suffix => return Err(EvalReject::Mismatch),
                };
                Ok(StackVal::Scratch(trimmed))
            }
            StackVal::Number(_) | StackVal::Expression(_) | StackVal::Float(..) => {
                Err(EvalReject::Undefined)
            }
        }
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
    Ok(Scalar::Bytes(EvalBytes(
        prefix.get(lo..hi).ok_or(EvalReject::Undefined)?,
    )))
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
    Ok(Scalar::Bytes(EvalBytes(
        suffix.get(..len).ok_or(EvalReject::Undefined)?,
    )))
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

/// Count inline regex slots referenced inside `expr` (zero-alloc on leaves).
pub(super) fn count_expr_regexes(expr: &MatchValue) -> Count {
    if is_non_window_leaf(expr) == Flag::Raised {
        return Count(0);
    }
    let mut total = 0_usize;
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        if matches!(
            cur,
            MatchValue::CountMatches(..) | MatchValue::DistinctMatches(..)
        ) {
            total += 1;
        }
        push_all_value_children(cur, &mut stack);
    }
    Count(total)
}

/// Count `ChildCount` subexpressions inside `expr` (zero-alloc on leaves).
pub(super) fn count_child_counts(expr: &MatchValue) -> Count {
    if matches!(expr, MatchValue::ChildCount(..)) {
        return Count(1);
    }
    if is_non_window_leaf(expr) == Flag::Raised {
        return Count(0);
    }
    let mut total = 0_usize;
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        if matches!(cur, MatchValue::ChildCount(..)) {
            total += 1;
        } else {
            push_all_value_children(cur, &mut stack);
        }
    }
    Count(total)
}

/// Count distinct non-overlapping matches of `regex` in `haystack`.
#[inline]
pub(super) fn regex_distinct_matches(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Count {
    Count(match regex {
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
    })
}

/// Count Unicode scalar values (falling back to byte length for non-UTF-8) in `bytes`.
pub(super) fn char_len_int(bytes: SourceBytes<'_>) -> Result<EvalInt, EvalReject> {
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
    Ok(EvalInt(num))
}

/// Apply checked integer addition or subtraction to `lhs` and `rhs`.
pub(super) fn arith_int(lhs: EvalInt, rhs: EvalInt, op: ArithOp) -> Result<EvalInt, EvalReject> {
    match op {
        ArithOp::Add => lhs.0.checked_add(rhs.0),
        ArithOp::Sub => lhs.0.checked_sub(rhs.0),
    }
    .map(EvalInt)
    .ok_or(EvalReject::Undefined)
}
