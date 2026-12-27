//! Pure scalar transforms, tuple encoding, gap scanning, regex match counting, and collection row helpers.

use super::super::types::{
    AffixSide, ArithOp, EvalBytes, EvalInt, EvalReject, FactEntry, FactRow, MatchSlice,
    RenderedItem, Scalar, TupleBuf,
};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{BoundSlot, NodeIdentity, SourceBytes};
use rustc_hash::FxHashSet;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::borrow::Cow;
use std::fmt::Write as _;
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

/// Encode one scalar tuple element into a canonical byte buffer for set/equality comparison.
#[inline]
pub(super) fn encode_tuple_element(val: Scalar<'_>, buf: &mut TupleBuf) -> Result<(), EvalReject> {
    match val {
        Scalar::Bytes(bytes_val) => {
            let bytes = bytes_val.0.as_ref();
            let Ok(len) = u32::try_from(bytes.len()) else {
                return Err(EvalReject::Undefined);
            };
            buf.0.push(0x01_u8);
            buf.0.extend_from_slice(&len.to_le_bytes());
            buf.0.extend_from_slice(bytes);
            Ok(())
        }
        Scalar::Number(num) => {
            buf.0.push(0x02_u8);
            buf.0.extend_from_slice(&num.0.to_le_bytes());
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

/// Count the number of inline regex slots referenced inside `expr` (iterative worklist).
pub(super) fn count_expr_regexes(expr: &MatchValue) -> Count {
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

/// Count the number of `ChildCount` subexpressions inside `expr` (iterative worklist).
pub(super) fn count_child_counts(expr: &MatchValue) -> Count {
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

/// Appends the Unicode lowercase expansion of one scalar `ch` (at most 3 chars) to `out`.
#[inline]
fn push_char_lowercase_utf8(ch: char, out: &mut Vec<u8>, utf8_buf: &mut [u8; 4]) {
    for lc in ch.to_lowercase() {
        out.extend_from_slice(lc.encode_utf8(utf8_buf).as_bytes());
    }
}

/// Lowercase `bytes`, using fast ASCII lowering when valid ASCII and UTF-8 lowering otherwise.
pub(super) fn lower_scalar(bytes: SourceBytes<'_>) -> Scalar<'static> {
    let mut out = Vec::with_capacity(bytes.0.len());
    if bytes.0.is_ascii() {
        out.extend(bytes.0.iter().map(u8::to_ascii_lowercase));
    } else if let Ok(text) = str::from_utf8(bytes.0) {
        let mut utf8_buf = [0_u8; 4];
        for ch in text.chars() {
            push_char_lowercase_utf8(ch, &mut out, &mut utf8_buf);
        }
    } else {
        out.extend(bytes.0.iter().map(u8::to_ascii_lowercase));
    }
    Scalar::Bytes(EvalBytes(Cow::Owned(out)))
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

/// Scan one contiguous ASCII digit run starting at `*idx` and append its length-prefixed natural key.
fn append_natural_digit_run(
    raw: &[u8],
    idx: &mut usize,
    out: &mut Vec<u8>,
) -> Result<(), EvalReject> {
    /// Fallback significant digit slice for all-zero runs.
    const ZERO_DIGIT: &[u8] = b"0";
    let start = *idx;
    while raw.get(*idx).is_some_and(u8::is_ascii_digit) {
        *idx += 1;
    }
    let run = raw.get(start..*idx).ok_or(EvalReject::Undefined)?;
    let sig = match run.iter().position(|&digit| digit != b'0') {
        Some(pos) => run.get(pos..).ok_or(EvalReject::Undefined)?,
        None => ZERO_DIGIT,
    };
    let Ok(len) = u32::try_from(sig.len()) else {
        return Err(EvalReject::Undefined);
    };
    let [b0, b1, b2, b3] = len.to_be_bytes();
    out.push(0x01_u8);
    out.extend_from_slice(&[
        hex_nibble(b0 >> 4_u8),
        hex_nibble(b0),
        hex_nibble(b1 >> 4_u8),
        hex_nibble(b1),
        hex_nibble(b2 >> 4_u8),
        hex_nibble(b2),
        hex_nibble(b3 >> 4_u8),
        hex_nibble(b3),
    ]);
    out.extend_from_slice(sig);
    out.push(0x00_u8);
    Ok(())
}

/// Encode `bytes` into a natural-sort comparison key with length-prefixed numeric runs.
pub(super) fn natural_key_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    let raw = bytes.0;
    let mut out = Vec::with_capacity(raw.len() + 16);
    let mut idx = 0_usize;
    while let Some(&byte) = raw.get(idx) {
        if byte.is_ascii_digit() {
            append_natural_digit_run(raw, &mut idx, &mut out)?;
        } else {
            out.push(byte);
            idx += 1;
        }
    }
    Ok(Scalar::Bytes(EvalBytes(Cow::Owned(out))))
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

/// Precomputed position of the target capture slot inside `FactRow::bindings`.
#[derive(Clone, Copy)]
enum BindingSlotPos {
    /// Target slot does not appear in `bindings`.
    Absent,
    /// Zero-based index inside `bindings`.
    At(usize),
}

/// Clone `row` for one expanded collection item, updating `slot_pos` in O(1).
fn build_collection_item_row<N>(
    row: &FactRow<N>,
    slot_pos: BindingSlotPos,
    slot: Count,
    property: SyntaxProperty,
    parent_binding: BoundSlot<N>,
    item: &SyntaxItem,
) -> Result<FactRow<N>, WalkError>
where
    N: Copy,
{
    let (mut next_bindings, mut next_facts) = (row.bindings.clone(), row.facts.clone());
    if let BindingSlotPos::At(idx) = slot_pos
        && let Some(entry) = next_bindings.get_mut(idx)
    {
        apply_collection_item_span(entry, parent_binding, property, item)?;
    }
    let rendered = render_item(property, item)?;
    next_facts.push(FactEntry {
        slot,
        prop: property,
        val: SyntaxValue::Text(rendered.0),
    });
    Ok(FactRow {
        bindings: next_bindings,
        facts: next_facts,
        anc_counts: row.anc_counts.clone(),
    })
}

/// Expand one collection-valued syntax property into per-item candidate rows.
pub(super) fn expand_collection_items<N>(
    row: &FactRow<N>,
    slot: Count,
    property: SyntaxProperty,
    parent_binding: BoundSlot<N>,
    items: &[SyntaxItem],
    work: &mut Vec<FactRow<N>>,
) -> Result<(), WalkError>
where
    N: Copy,
{
    let slot_pos = match row.bindings.iter().position(|bound| bound.slot == slot) {
        Some(idx) => BindingSlotPos::At(idx),
        None => BindingSlotPos::Absent,
    };
    for item in items.iter().rev() {
        work.push(build_collection_item_row(
            row,
            slot_pos,
            slot,
            property,
            parent_binding,
            item,
        )?);
    }
    Ok(())
}

/// Clone `row` for one flow-path witness span, updating `slot_pos` in O(1).
fn build_path_witness_row<N>(
    row: &FactRow<N>,
    slot_pos: BindingSlotPos,
    slot: Count,
    property: SyntaxProperty,
    val: &SyntaxValue,
    span: ByteSpan,
) -> FactRow<N>
where
    N: Copy,
{
    let (mut next_bindings, mut next_facts) = (row.bindings.clone(), row.facts.clone());
    if let BindingSlotPos::At(idx) = slot_pos
        && let Some(target) = next_bindings.get_mut(idx)
    {
        target.start = span.start;
        target.end = span.end;
    }
    next_facts.push(FactEntry {
        slot,
        prop: property,
        val: val.clone(),
    });
    FactRow {
        bindings: next_bindings,
        facts: next_facts,
        anc_counts: row.anc_counts.clone(),
    }
}

/// Clone `row` once per flow-path witness span, updating `slot` to the witness span.
pub(super) fn push_path_rows<N>(
    row: &FactRow<N>,
    slot: Count,
    property: SyntaxProperty,
    val: &SyntaxValue,
    spans: Vec<ByteSpan>,
    next: &mut Vec<FactRow<N>>,
) where
    N: Copy,
{
    let slot_pos = match row.bindings.iter().position(|bound| bound.slot == slot) {
        Some(idx) => BindingSlotPos::At(idx),
        None => BindingSlotPos::Absent,
    };
    for span in spans {
        next.push(build_path_witness_row(
            row, slot_pos, slot, property, val, span,
        ));
    }
}

/// Render one collection item's typed key into its canonical comparison text.
fn render_item(prop: SyntaxProperty, item: &SyntaxItem) -> Result<RenderedItem, WalkError> {
    let name: NameText<'static> = match (prop, &item.key) {
        (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(val)) => (*val).into(),
        (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(val)) => (*val).into(),
        (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(val)) => (*val).into(),
        (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(val)) => (*val).into(),
        (
            SyntaxProperty::PatternCharacter,
            SyntaxItemKey::PatternCharacter { escape, code_point },
        ) => {
            let notation = NameText::from(*escape);
            let mut text = String::with_capacity(notation.0.len() + 16);
            text.push_str(notation.0.as_ref());
            if let CharacterEscape::Octal(digits) = escape {
                text.push(' ');
                if write!(text, "{digits}").is_err() {
                    // Writing to an in-memory String is infallible.
                }
            }
            text.push_str(" U+");
            if write!(text, "{code_point:04X}").is_err() {
                // Writing to an in-memory String is infallible.
            }
            return Ok(RenderedItem(text.into()));
        }
        (
            SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration,
            SyntaxItemKey::Text(text),
        ) => return Ok(RenderedItem(text.as_ref().into())),
        _ => return Err(WalkError::Library),
    };
    Ok(RenderedItem(name.0.into()))
}

/// Project one collection item's absolute or parent-relative byte span onto `slot_binding`.
fn apply_collection_item_span<N>(
    slot_binding: &mut BoundSlot<N>,
    parent_binding: BoundSlot<N>,
    property: SyntaxProperty,
    item: &SyntaxItem,
) -> Result<(), WalkError>
where
    N: Copy,
{
    if matches!(
        property,
        SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
    ) {
        slot_binding.start = item.span.start;
        slot_binding.end = item.span.end;
        if property == SyntaxProperty::BindingDeclaration {
            slot_binding.id = NodeIdentity {
                start: slot_binding.start,
                end: slot_binding.end,
                kind: KindBits(0),
            };
        }
        return Ok(());
    }
    slot_binding.start = Offset(
        parent_binding
            .start
            .0
            .checked_add(item.span.start.0)
            .ok_or(WalkError::Library)?,
    );
    slot_binding.end = Offset(
        parent_binding
            .start
            .0
            .checked_add(item.span.end.0)
            .ok_or(WalkError::Library)?,
    );
    if slot_binding.start > slot_binding.end || slot_binding.end > parent_binding.end {
        return Err(WalkError::Library);
    }
    Ok(())
}
