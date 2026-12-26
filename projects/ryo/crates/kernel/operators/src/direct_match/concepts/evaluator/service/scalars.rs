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
use std::str;

#[inline]
pub(super) fn leading_gap_scalar<'a>(
    src: SourceBytes<'a>,
    start: Offset,
) -> Result<Scalar<'a>, EvalReject> {
    let hi = usize::try_from(start.0).map_err(|_| EvalReject::Undefined)?;
    let prefix = src.0.get(..hi).ok_or(EvalReject::Undefined)?;
    let mut lo = hi;
    while lo > 0 && matches!(prefix[lo - 1], b' ' | b'\t' | b'\r' | b'\n') {
        lo -= 1;
    }
    Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(&prefix[lo..hi]))))
}

#[inline]
pub(super) fn trailing_gap_scalar<'a>(
    src: SourceBytes<'a>,
    end: Offset,
) -> Result<Scalar<'a>, EvalReject> {
    let lo = usize::try_from(end.0).map_err(|_| EvalReject::Undefined)?;
    let suffix = src.0.get(lo..).ok_or(EvalReject::Undefined)?;
    let mut len = 0_usize;
    while len < suffix.len() && matches!(suffix[len], b' ' | b'\t' | b'\r' | b'\n') {
        len += 1;
    }
    Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(&suffix[..len]))))
}

#[inline]
pub(super) fn encode_tuple_element(val: Scalar<'_>, buf: &mut TupleBuf) -> Result<(), EvalReject> {
    match val {
        Scalar::Bytes(b) => {
            let bytes = b.0.as_ref();
            let len = u32::try_from(bytes.len()).map_err(|_| EvalReject::Undefined)?;
            buf.0.push(0x01_u8);
            buf.0.extend_from_slice(&len.to_le_bytes());
            buf.0.extend_from_slice(bytes);
            Ok(())
        }
        Scalar::Number(n) => {
            buf.0.push(0x02_u8);
            buf.0.extend_from_slice(&n.0.to_le_bytes());
            Ok(())
        }
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}

#[inline]
pub(super) fn regex_is_match(re: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let matched = match re {
        CompiledRegex::StartsWith(p) => hay.0.starts_with(p),
        CompiledRegex::EndsWith(s) => hay.0.ends_with(s),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|w| w.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            hay.0.len() == 1
                && hay.0[0] < 128
                && (mask[usize::from(hay.0[0] >> 6)] & (1_u64 << (hay.0[0] & 63))) != 0
        }
        CompiledRegex::Full { regex, .. } => regex.is_match(hay.0),
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

pub(super) fn count_expr_regexes(v: &MatchValue) -> Count {
    match v {
        MatchValue::CountMatches(i, _) | MatchValue::DistinctMatches(i, _) => {
            Count(1 + count_expr_regexes(i).0)
        }
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            count_expr_regexes(i)
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => count_expr_regexes(i),
        MatchValue::Tuple(items) => Count(items.iter().map(|it| count_expr_regexes(it).0).sum()),
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            Count(count_expr_regexes(a).0 + count_expr_regexes(b).0)
        }
        _ => Count(0),
    }
}

#[inline]
pub(super) fn regex_distinct_matches(re: &CompiledRegex, hay: SourceBytes<'_>) -> Count {
    let total = match re {
        CompiledRegex::Full { regex, .. } => {
            let mut seen: FxHashSet<MatchSlice<'_>> = FxHashSet::default();
            for m in regex.find_iter(hay.0) {
                seen.extend([MatchSlice(m.as_bytes())]);
            }
            seen.len()
        }
        CompiledRegex::StartsWith(_)
        | CompiledRegex::EndsWith(_)
        | CompiledRegex::ExactOneOf(_)
        | CompiledRegex::SingleByteClass(_) => {
            usize::from(regex_is_match(re, hay) == Flag::Raised)
        }
    };
    Count(total)
}

pub(super) fn count_child_counts(v: &MatchValue) -> Count {
    match v {
        MatchValue::ChildCount(..) => Count(1),
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            count_child_counts(i)
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => count_child_counts(i),
        MatchValue::Tuple(items) => {
            Count(items.iter().map(|it| count_child_counts(it).0).sum())
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            Count(count_child_counts(a).0 + count_child_counts(b).0)
        }
        _ => Count(0),
    }
}

pub(super) fn apply_affix_scalar<'a>(
    b: EvalBytes<'a>,
    needle: SourceBytes<'_>,
    side: AffixSide,
) -> Result<Scalar<'a>, EvalReject> {
    Ok(Scalar::Bytes(EvalBytes(match b.0 {
        Cow::Borrowed(s) => Cow::Borrowed(
            (match side {
                AffixSide::Prefix => s.strip_prefix(needle.0),
                AffixSide::Suffix => s.strip_suffix(needle.0),
            })
            .ok_or(EvalReject::Mismatch)?,
        ),
        Cow::Owned(v) => Cow::Owned(
            (match side {
                AffixSide::Prefix => v.strip_prefix(needle.0),
                AffixSide::Suffix => v.strip_suffix(needle.0),
            })
            .ok_or(EvalReject::Mismatch)?
            .to_vec(),
        ),
    })))
}

pub(super) fn char_len_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    let len = match str::from_utf8(bytes.0) {
        Ok(s) => s.chars().count(),
        Err(_) => bytes.0.len(),
    };
    let n = i64::try_from(len).map_err(|_| EvalReject::Undefined)?;
    Ok(Scalar::Number(EvalInt(n)))
}

pub(super) fn lower_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    let out = if bytes.0.is_ascii() {
        bytes.0.to_ascii_lowercase()
    } else if let Ok(text) = str::from_utf8(bytes.0) {
        text.to_lowercase().into_bytes()
    } else {
        bytes.0.to_ascii_lowercase()
    };
    Ok(Scalar::Bytes(EvalBytes(Cow::Owned(out))))
}

pub(super) fn natural_key_scalar(bytes: SourceBytes<'_>) -> Result<Scalar<'static>, EvalReject> {
    const ZERO_DIGIT: &[u8] = &[b'0'];
    let raw = bytes.0;
    let mut out = Vec::with_capacity(raw.len() + 16);
    let mut i = 0;
    while i < raw.len() {
        if raw[i].is_ascii_digit() {
            let start = i;
            while i < raw.len() && raw[i].is_ascii_digit() {
                i += 1;
            }
            let run = &raw[start..i];
            let sig = match run.iter().position(|&b| b != b'0') {
                Some(pos) => &run[pos..],
                None => ZERO_DIGIT,
            };
            let len = u32::try_from(sig.len()).map_err(|_| EvalReject::Undefined)?;
            out.push(0x01);
            for shift in [28_u32, 24, 20, 16, 12, 8, 4, 0] {
                let nib = ((len >> shift) & 0x0f) as u8;
                out.push(if nib < 10 { b'0' + nib } else { b'a' + (nib - 10) });
            }
            out.extend_from_slice(sig);
            out.push(0x00);
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    Ok(Scalar::Bytes(EvalBytes(Cow::Owned(out))))
}

pub(super) fn arith_scalar(
    a: EvalInt,
    b: EvalInt,
    op: ArithOp,
) -> Result<Scalar<'static>, EvalReject> {
    let out = match op {
        ArithOp::Add => a.0.checked_add(b.0),
        ArithOp::Sub => a.0.checked_sub(b.0),
    }
    .ok_or(EvalReject::Undefined)?;
    Ok(Scalar::Number(EvalInt(out)))
}

pub(super) fn expand_collection_items<N: Copy>(
    row: &FactRow<N>,
    slot: Count,
    property: SyntaxProperty,
    parent_binding: BoundSlot<N>,
    items: &[SyntaxItem],
    work: &mut Vec<FactRow<N>>,
) -> Result<(), WalkError> {
    for item in items.iter().rev() {
        let (mut nb, mut nf) = (row.bindings.clone(), row.facts.clone());
        if let Some(e) = nb.iter_mut().find(|s| s.slot == slot) {
            apply_collection_item_span(e, parent_binding, property, item)?;
        }
        let rendered = render_item(property, item)?;
        nf.push(FactEntry {
            slot,
            prop: property,
            val: SyntaxValue::Text(rendered.0),
        });
        work.push(FactRow {
            bindings: nb,
            facts: nf,
            anc_kinds: row.anc_kinds.clone(),
        });
    }
    Ok(())
}

pub(super) fn push_path_rows<N: Copy>(
    row: &FactRow<N>,
    slot: Count,
    property: SyntaxProperty,
    val: SyntaxValue,
    spans: Vec<ByteSpan>,
    next: &mut Vec<FactRow<N>>,
) {
    for sp in spans {
        let (mut nb, mut nf) = (row.bindings.clone(), row.facts.clone());
        if let Some(t) = nb.iter_mut().find(|s| s.slot == slot) {
            t.start = sp.start;
            t.end = sp.end;
        }
        nf.push(FactEntry {
            slot,
            prop: property,
            val: val.clone(),
        });
        next.push(FactRow {
            bindings: nb,
            facts: nf,
            anc_kinds: row.anc_kinds.clone(),
        });
    }
}

fn render_item(prop: SyntaxProperty, item: &SyntaxItem) -> Result<RenderedItem, WalkError> {
    let n: NameText<'static> = match (prop, &item.key) {
        (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(v)) => (*v).into(),
        (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(v)) => (*v).into(),
        (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(v)) => (*v).into(),
        (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(v)) => (*v).into(),
        (
            SyntaxProperty::PatternCharacter,
            SyntaxItemKey::PatternCharacter { escape, code_point },
        ) => {
            let not = NameText::from(*escape);
            let text = match escape {
                CharacterEscape::Octal(d) => format!("{} {d} U+{code_point:04X}", not.0),
                _ => format!("{} U+{code_point:04X}", not.0),
            };
            return Ok(RenderedItem(text.into()));
        }
        (
            SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration,
            SyntaxItemKey::Text(t),
        ) => return Ok(RenderedItem(t.as_ref().into())),
        _ => return Err(WalkError::Library),
    };
    Ok(RenderedItem(n.0.into()))
}

fn apply_collection_item_span<N: Copy>(
    slot_binding: &mut BoundSlot<N>,
    parent_binding: BoundSlot<N>,
    property: SyntaxProperty,
    item: &SyntaxItem,
) -> Result<(), WalkError> {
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
