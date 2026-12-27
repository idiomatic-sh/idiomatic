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
use std::rc::Rc;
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

impl TupleBuf {
    /// Encode one scalar tuple element into this canonical byte buffer for set/equality comparison.
    #[inline]
    fn encode_element(&mut self, val: Scalar<'_>) -> Result<(), EvalReject> {
        match val {
            Scalar::Bytes(bytes_val) => {
                let bytes = bytes_val.0.as_ref();
                let Ok(len) = u32::try_from(bytes.len()) else {
                    return Err(EvalReject::Undefined);
                };
                self.0.push(0x01_u8);
                self.0.extend_from_slice(&len.to_le_bytes());
                self.0.extend_from_slice(bytes);
                Ok(())
            }
            Scalar::Number(num) => {
                self.0.push(0x02_u8);
                self.0.extend_from_slice(&num.0.to_le_bytes());
                Ok(())
            }
            Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
        }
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

/// Reusable UTF-8 lowercase encoding buffer avoiding per-character heap allocations.
struct LowerUtf8Buf {
    /// Accumulated lowercase UTF-8 bytes.
    out: Vec<u8>,
    /// Stack scratch buffer for encoding one Unicode scalar.
    utf8_buf: [u8; 4],
}

impl LowerUtf8Buf {
    /// Appends the Unicode lowercase expansion of one scalar `ch` (at most 3 chars) to `self.out`.
    #[inline]
    fn push_char(&mut self, ch: char) {
        for lc in ch.to_lowercase() {
            self.out
                .extend_from_slice(lc.encode_utf8(&mut self.utf8_buf).as_bytes());
        }
    }
}

/// Lowercase `bytes`, using fast ASCII lowering when valid ASCII and UTF-8 lowering otherwise.
pub(super) fn lower_scalar(bytes: SourceBytes<'_>) -> Scalar<'static> {
    if bytes.0.is_ascii() {
        let mut out = Vec::with_capacity(bytes.0.len());
        out.extend(bytes.0.iter().map(u8::to_ascii_lowercase));
        return Scalar::Bytes(EvalBytes(Cow::Owned(out)));
    }
    if let Ok(text) = str::from_utf8(bytes.0) {
        let mut buf = LowerUtf8Buf {
            out: Vec::with_capacity(bytes.0.len()),
            utf8_buf: [0_u8; 4],
        };
        for ch in text.chars() {
            buf.push_char(ch);
        }
        return Scalar::Bytes(EvalBytes(Cow::Owned(buf.out)));
    }
    let mut out = Vec::with_capacity(bytes.0.len());
    out.extend(bytes.0.iter().map(u8::to_ascii_lowercase));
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

/// Natural-sort key buffer encoding length-prefixed numeric runs without nested scans.
struct NaturalKeyBuf {
    /// Accumulated natural-sort key bytes.
    out: Vec<u8>,
}

impl NaturalKeyBuf {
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
}

/// Encode `bytes` into a natural-sort comparison key with length-prefixed numeric runs.
pub(super) fn natural_key_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    let raw = bytes.0;
    let mut buf = NaturalKeyBuf {
        out: Vec::with_capacity(raw.len() + 16),
    };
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
            buf.append_digit_run(run)?;
            idx += run_len;
        } else {
            buf.out.push(byte);
            idx += 1;
        }
    }
    Ok(Scalar::Bytes(EvalBytes(Cow::Owned(buf.out))))
}

/// Concatenate two byte scalars into one owned byte scalar.
pub(super) fn concat_bytes_scalar(left: &EvalBytes<'_>, right: &EvalBytes<'_>) -> Scalar<'static> {
    let mut joined = Vec::with_capacity(left.0.len() + right.0.len());
    joined.extend_from_slice(left.0.as_ref());
    joined.extend_from_slice(right.0.as_ref());
    Scalar::Bytes(EvalBytes(Cow::Owned(joined)))
}

/// Encode the trailing `count` scalars of `values` into one canonical tuple byte scalar.
pub(super) fn encode_tuple_scalar(
    values: &mut Vec<Scalar<'_>>,
    count: usize,
) -> Result<Scalar<'static>, EvalReject> {
    let base = values
        .len()
        .checked_sub(count)
        .ok_or(EvalReject::Undefined)?;
    let mut buf = TupleBuf(Vec::with_capacity(count * 16));
    for val in values.drain(base..) {
        buf.encode_element(val)?;
    }
    Ok(Scalar::Bytes(EvalBytes(Cow::Owned(buf.0))))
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

/// Reusable item-text renderer and row expander sharing immutable `Rc` buffers across expanded rows.
struct CollectionExpander<'a, N> {
    /// Source row being expanded.
    row: &'a FactRow<N>,
    /// Precomputed slot index in `row.bindings`.
    slot_pos: BindingSlotPos,
    /// Target capture slot receiving the expanded item.
    slot: Count,
    /// Collection syntax property being expanded.
    property: SyntaxProperty,
    /// Parent binding providing base span for relative collection items.
    parent_binding: BoundSlot<N>,
    /// Reusable formatting buffer for `PatternCharacter` keys.
    text_buf: String,
}

impl<N> CollectionExpander<'_, N>
where
    N: Copy,
{
    /// Render one collection item's typed key into its canonical comparison text using `self.text_buf`.
    fn render_item(&mut self, item: &SyntaxItem) -> Result<RenderedItem, WalkError> {
        const TEXT_BUF_RETAIN_CAP: usize = 64;
        let name: NameText<'static> = match (self.property, &item.key) {
            (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(val)) => {
                (*val).into()
            }
            (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(val)) => (*val).into(),
            (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(val)) => (*val).into(),
            (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(val)) => (*val).into(),
            (
                SyntaxProperty::PatternCharacter,
                SyntaxItemKey::PatternCharacter { escape, code_point },
            ) => {
                let notation = NameText::from(*escape);
                self.text_buf.clear();
                if self.text_buf.capacity() > TEXT_BUF_RETAIN_CAP {
                    self.text_buf.shrink_to(TEXT_BUF_RETAIN_CAP);
                }
                self.text_buf.push_str(notation.0.as_ref());
                if let CharacterEscape::Octal(digits) = escape {
                    self.text_buf.push(' ');
                    if write!(self.text_buf, "{digits}").is_err() {
                        // Writing to an in-memory String is infallible.
                    }
                }
                self.text_buf.push_str(" U+");
                if write!(self.text_buf, "{code_point:04X}").is_err() {
                    // Writing to an in-memory String is infallible.
                }
                return Ok(RenderedItem(self.text_buf.as_str().into()));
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

    /// Compute the updated `BoundSlot` for one expanded collection item.
    fn project_item_binding(
        &self,
        base: BoundSlot<N>,
        item: &SyntaxItem,
    ) -> Result<BoundSlot<N>, WalkError> {
        let mut updated = base;
        if matches!(
            self.property,
            SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
        ) {
            updated.start = item.span.start;
            updated.end = item.span.end;
            if self.property == SyntaxProperty::BindingDeclaration {
                updated.id = NodeIdentity {
                    start: updated.start,
                    end: updated.end,
                    kind: KindBits(0),
                };
            }
            return Ok(updated);
        }
        updated.start = Offset(
            self.parent_binding
                .start
                .0
                .checked_add(item.span.start.0)
                .ok_or(WalkError::Library)?,
        );
        updated.end = Offset(
            self.parent_binding
                .start
                .0
                .checked_add(item.span.end.0)
                .ok_or(WalkError::Library)?,
        );
        if updated.start > updated.end || updated.end > self.parent_binding.end {
            return Err(WalkError::Library);
        }
        Ok(updated)
    }

    /// Materialize one expanded `FactRow` sharing `Rc` facts and `anc_counts` in O(1).
    fn build_item_row(&mut self, item: &SyntaxItem) -> Result<FactRow<N>, WalkError> {
        let mut next_bindings = Vec::from(self.row.bindings.as_slice());
        if let BindingSlotPos::At(idx) = self.slot_pos
            && let Some(entry) = next_bindings.get_mut(idx)
        {
            *entry = self.project_item_binding(*entry, item)?;
        }
        let rendered = self.render_item(item)?;
        let mut next_facts: Vec<FactEntry> = self.row.facts.iter().map(FactEntry::share).collect();
        next_facts.push(FactEntry {
            slot: self.slot,
            prop: self.property,
            val: Rc::new(SyntaxValue::Text(rendered.0)),
        });
        Ok(FactRow {
            bindings: next_bindings,
            facts: next_facts,
            anc_counts: Rc::clone(&self.row.anc_counts),
        })
    }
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
    let mut expander = CollectionExpander {
        row,
        slot_pos,
        slot,
        property,
        parent_binding,
        text_buf: String::with_capacity(32),
    };
    work.reserve(items.len());
    for item in items.iter().rev() {
        work.push(expander.build_item_row(item)?);
    }
    Ok(())
}

/// Build one flow-path witness row sharing `Rc` facts and `anc_counts` in O(1).
fn build_path_witness_row<N>(
    row: &FactRow<N>,
    slot_pos: BindingSlotPos,
    slot: Count,
    property: SyntaxProperty,
    val: &Rc<SyntaxValue>,
    span: ByteSpan,
) -> FactRow<N>
where
    N: Copy,
{
    let mut next_bindings = Vec::from(row.bindings.as_slice());
    if let BindingSlotPos::At(idx) = slot_pos
        && let Some(target) = next_bindings.get_mut(idx)
    {
        target.start = span.start;
        target.end = span.end;
    }
    let mut next_facts: Vec<FactEntry> = row.facts.iter().map(FactEntry::share).collect();
    next_facts.push(FactEntry {
        slot,
        prop: property,
        val: Rc::clone(val),
    });
    FactRow {
        bindings: next_bindings,
        facts: next_facts,
        anc_counts: Rc::clone(&row.anc_counts),
    }
}

/// Materialize one candidate row per flow-path witness span, updating `slot` to the witness span.
pub(super) fn push_path_rows<N>(
    row: &FactRow<N>,
    slot: Count,
    property: SyntaxProperty,
    val: &Rc<SyntaxValue>,
    spans: Vec<ByteSpan>,
    next: &mut Vec<FactRow<N>>,
) where
    N: Copy,
{
    let slot_pos = match row.bindings.iter().position(|bound| bound.slot == slot) {
        Some(idx) => BindingSlotPos::At(idx),
        None => BindingSlotPos::Absent,
    };
    next.reserve(spans.len());
    for span in spans {
        next.push(build_path_witness_row(
            row, slot_pos, slot, property, val, span,
        ));
    }
}
