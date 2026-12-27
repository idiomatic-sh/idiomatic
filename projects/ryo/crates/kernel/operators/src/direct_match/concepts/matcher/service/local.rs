//! Pure local register predicate helpers, inline fact checks, and capture builders.

use super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::types::{Cand, KeyNum};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, InlineKinds, JoinAffix,
    KIND_WILDCARD, KindFilter, KindSpec, RequiredNeedle,
};
use crate::direct_match::schema::internal::{AncKindsRef, DirectBoundNode, FactBytes};
use crate::direct_match::schema::{BoundSlot, MatcherTiming, NodeIdentity, SourceBytes};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKey, SyntaxItemKey, SyntaxValue,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits, NameText, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use std::cmp::Ordering;

/// Return `Flag::Raised` for single-valued textual properties that support zero-alloc `with_fact_bytes`.
#[inline]
pub(super) const fn is_borrowed_text_fact(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
        SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::BindingKind
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::ConstantKey
            | SyntaxProperty::PatternFlags
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` if `word` is one of the item-form `BindingTarget` tags (`"string"` or `"template"`).
#[inline]
fn is_binding_target_item_tag(word: &[u8]) -> Flag {
    if word == b"string" || word == b"template" {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` when `(prop, op, expected)` can be evaluated directly via zero-alloc `with_fact_bytes`.
#[inline]
pub(super) fn is_borrowed_bytes_cmp(prop: SyntaxProperty, op: Comparison, expected: &[u8]) -> Flag {
    if is_borrowed_text_fact(prop) == Flag::Raised {
        return Flag::Raised;
    }
    if prop == SyntaxProperty::BindingTarget
        && op == Comparison::Equal
        && is_binding_target_item_tag(expected) == Flag::Lowered
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` when `test` can be evaluated directly via zero-alloc `with_fact_bytes`.
#[inline]
pub(super) fn is_borrowed_fact_test(test: &CompiledFactTest) -> Flag {
    if is_borrowed_text_fact(test.property) == Flag::Raised {
        return Flag::Raised;
    }
    if test.property != SyntaxProperty::BindingTarget {
        return Flag::Lowered;
    }
    let ok = match (&test.operator, &test.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(word) | CompiledFactConst::BytesCi(word)) => {
            is_binding_target_item_tag(word.as_ref()) == Flag::Lowered
        }
        (Comparison::In, CompiledFactConst::ByteSet(set) | CompiledFactConst::ByteSetCi(set)) => {
            set.iter()
                .all(|word| is_binding_target_item_tag(word.as_ref()) == Flag::Lowered)
        }
        _ => false,
    };
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Test whether an ASCII byte bit is set in a 2-word 128-bit ASCII bitmap.
#[inline]
const fn ascii_mask_has(mask: &[u64; 2], byte: u8) -> Flag {
    if byte >= ASCII_LIMIT {
        return Flag::Lowered;
    }
    let word = if (byte >> WORD_SHIFT) == 0 {
        mask[0]
    } else {
        mask[1]
    };
    if (word & (1_u64 << (byte & WORD_MASK))) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Map an ordering comparison outcome according to relational `op`.
#[inline]
pub(super) const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Borrow the byte slice of `src` covered by `span`, failing cleanly on out-of-bounds spans.
#[inline]
pub(super) fn slice_of(src: SourceBytes<'_>, span: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let Ok(lo) = usize::try_from(span.start.0) else {
        return Err(WalkError::Library);
    };
    let Ok(hi) = usize::try_from(span.end.0) else {
        return Err(WalkError::Library);
    };
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

/// Return `Flag::Raised` when granular per-concept matcher timing is active.
#[inline]
pub(super) const fn timing_is_active(timing: &MatcherTiming<'_>) -> Flag {
    match timing {
        MatcherTiming::Unobserved => Flag::Lowered,
        MatcherTiming::Active(_) => Flag::Raised,
    }
}

/// Test whether `kind` satisfies an inline 0/1/2-kind filter.
#[inline]
pub(super) fn inline_kinds_matches(kinds: InlineKinds, kind: KindBits) -> Flag {
    if kinds.k0 == KIND_WILDCARD {
        return Flag::Raised;
    }
    let raw = u16::from(kind);
    if raw == kinds.k0 || (kinds.k1 != KIND_WILDCARD && raw == kinds.k1) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether `kind` satisfies a general compiled `KindFilter`.
#[inline]
pub(super) fn kind_filter_matches(filter: &KindFilter, kind: KindBits) -> Flag {
    let matched = match filter {
        KindFilter::Any => true,
        KindFilter::One(first) => kind == *first,
        KindFilter::Two(first, second) => kind == *first || kind == *second,
        KindFilter::Mask(mask) => mask[kind] == Flag::Raised,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Test whether `kind` satisfies either an inline or general `KindSpec`.
#[inline]
pub(super) fn kind_spec_matches(spec: KindSpec<'_>, kind: KindBits) -> Flag {
    match spec {
        KindSpec::Inline(inline) => inline_kinds_matches(inline, kind),
        KindSpec::General(filter) => kind_filter_matches(filter, kind),
    }
}

/// Test whether candidate `cand`'s node or token kind satisfies `kinds`.
#[inline]
pub(super) fn cand_matches_kind<N>(cand: Cand<N>, kinds: &KindFilter) -> Flag
where
    N: Copy,
{
    match cand {
        Cand::Node { facts, .. } => kind_filter_matches(kinds, facts.kind),
        Cand::Token { token, .. } => kind_filter_matches(kinds, token.kind),
    }
}

/// Test whether `needle` occurs anywhere inside haystack `hay`.
#[inline]
pub(super) fn needle_is_in(needle: &CompiledNeedle, hay: SourceBytes<'_>) -> Flag {
    let matched = match needle {
        CompiledNeedle::Empty => true,
        CompiledNeedle::Byte(byte) => memchr::memchr(*byte, hay.0).is_some(),
        CompiledNeedle::NonAscii => !hay.0.is_ascii(),
        CompiledNeedle::Finder(_, finder) => finder.is_match(hay.0) == Flag::Raised,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Test whether compiled fast-path or full regex `regex` matches `hay`.
#[inline]
pub(super) fn regex_is_match(regex: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let matched = match regex {
        CompiledRegex::StartsWith(prefix) => hay.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => hay.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            matches!(hay.0, [byte] if ascii_mask_has(mask, *byte) == Flag::Raised)
        }
        CompiledRegex::PrefixAsciiClass(data) => hay
            .0
            .strip_prefix(data.prefix.as_ref())
            .is_some_and(|rest| {
                rest.len() >= usize::from(data.min_rep)
                    && rest
                        .iter()
                        .all(|&byte| ascii_mask_has(&data.class, byte) == Flag::Raised)
            }),
        CompiledRegex::AnyAsciiOrWords(data) => {
            hay.0
                .iter()
                .any(|&byte| ascii_mask_has(&data.mask, byte) == Flag::Raised)
                || data
                    .words
                    .iter()
                    .any(|word| memchr::memmem::find(hay.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(data) => {
            if hay.0.len() < data.min_len {
                false
            } else if data.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_has(&data.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                data.prefixes.iter().any(|prefix| hay.0.starts_with(prefix))
            }
        }
        CompiledRegex::Full(data) => {
            if hay.0.len() < data.min_len {
                false
            } else if data.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_has(&data.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                data.regex.is_match(hay.0) == Flag::Raised
            }
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Apply a prefix or suffix strip transform to a join comparison byte slice.
#[inline]
pub(super) fn apply_join_affix<'a>(affix: &JoinAffix, bytes: SourceBytes<'a>) -> SourceBytes<'a> {
    match affix {
        JoinAffix::None | JoinAffix::Add(_) => bytes,
        JoinAffix::StripPrefix(prefix) => {
            SourceBytes(bytes.0.strip_prefix(prefix.as_ref()).unwrap_or(bytes.0))
        }
        JoinAffix::StripSuffix(suffix) => {
            SourceBytes(bytes.0.strip_suffix(suffix.as_ref()).unwrap_or(bytes.0))
        }
    }
}

/// Project a text-like `SyntaxValue` into borrowed UTF-8 bytes.
#[inline]
pub(super) fn syntax_value_bytes(val: &SyntaxValue) -> FactBytes<'_> {
    match val {
        SyntaxValue::BindingState(state) => FactBytes::Bytes(NameText::from(*state).0.as_bytes()),
        SyntaxValue::BindingAccess(access) => {
            FactBytes::Bytes(NameText::from(*access).0.as_bytes())
        }
        SyntaxValue::PatternStatus(status) => {
            FactBytes::Bytes(NameText::from(*status).0.as_bytes())
        }
        SyntaxValue::Text(text) => FactBytes::Bytes(text.as_bytes()),
        SyntaxValue::Absent
        | SyntaxValue::Number(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => FactBytes::Absent,
    }
}

/// Compare two `ExpressionKey` values respecting structural compatibility.
#[inline]
pub(super) fn compare_expr_keys(lhs: &ExpressionKey, rhs: &ExpressionKey) -> Ordering {
    if Compatibility::from((lhs, rhs)) == Compatibility::Compatible {
        Ordering::Equal
    } else {
        lhs.cmp(rhs)
    }
}

/// Lazily populate and return the 0-based byte offsets of each source line start.
#[inline]
pub(super) fn ensure_line_starts<'a>(
    src: SourceBytes<'_>,
    line_starts: &'a mut Vec<Count>,
) -> &'a [Count] {
    if line_starts.is_empty() {
        line_starts.push(Count(0));
        let mut next_allowed = 0_usize;
        for idx in memchr::memchr2_iter(b'\n', b'\r', src.0) {
            if idx < next_allowed {
                continue;
            }
            next_allowed = if src.0.get(idx) == Some(&b'\r') && src.0.get(idx + 1) == Some(&b'\n') {
                idx + 2
            } else {
                idx + 1
            };
            line_starts.push(Count(next_allowed));
        }
    }
    line_starts
}

/// Test whether any compiled literal alternative in `alts` appears in `hay`.
#[inline]
fn any_needle_in(alts: &[CompiledNeedle], hay: SourceBytes<'_>) -> Flag {
    for needle in alts {
        if needle_is_in(needle, hay) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether every disjunctive needle group in `needles` matches `hay`.
#[inline]
pub(super) fn needles_ok(needles: &[RequiredNeedle], hay: SourceBytes<'_>) -> Flag {
    for RequiredNeedle::AnyOf(alts) in needles {
        if any_needle_in(alts, hay) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Evaluate a numeric fact comparison against `val`.
#[inline]
pub(super) fn check_fact_num(val: &SyntaxValue, op: Comparison, expected: KeyNum) -> Flag {
    match val {
        SyntaxValue::Absent | SyntaxValue::Items(_) => Flag::Lowered,
        SyntaxValue::Number(num) => apply_ord(op, i64::from(*num).cmp(&expected.0)),
        SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::Text(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. } => apply_ord(op, Ordering::Greater),
    }
}

/// Evaluate a byte-slice fact comparison against `val`.
#[inline]
pub(super) fn check_fact_bytes(
    val: &SyntaxValue,
    op: Comparison,
    expected: SourceBytes<'_>,
) -> Flag {
    match val {
        SyntaxValue::Absent => Flag::Lowered,
        SyntaxValue::Number(_) => apply_ord(op, Ordering::Less),
        SyntaxValue::Items(items) => {
            if items.iter().any(|item| {
                let SyntaxItemKey::Text(text) = &item.key else {
                    return false;
                };
                apply_ord(op, text.as_bytes().cmp(expected.0)) == Flag::Raised
            }) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        SyntaxValue::Text(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. } => match syntax_value_bytes(val) {
            FactBytes::Bytes(bytes) => apply_ord(op, bytes.cmp(expected.0)),
            FactBytes::Absent => apply_ord(op, Ordering::Greater),
        },
    }
}

/// Returns [`Flag::Raised`] if `needle` matches any literal in the compile-time `words` slice.
#[inline]
pub(super) fn word_list_matches(words: &[Box<[u8]>], needle: &[u8]) -> Flag {
    if words.iter().any(|item| item.as_ref() == needle) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Remaining lowercase-byte prefix cursor for allocation-free Unicode case-insensitive equality.
struct LowerPrefixCursor<'a> {
    /// Unmatched trailing bytes of the pre-lowercased target string.
    rest: &'a [u8],
}

impl LowerPrefixCursor<'_> {
    /// Advance `self.rest` past the UTF-8 lowercase expansion of one scalar `ch` (at most 3 chars).
    #[inline]
    fn strip_char(&mut self, ch: char) -> Flag {
        let mut utf8_buf = [0_u8; 4];
        for lc in ch.to_lowercase() {
            let encoded = lc.encode_utf8(&mut utf8_buf).as_bytes();
            let Some(tail) = self.rest.strip_prefix(encoded) else {
                return Flag::Lowered;
            };
            self.rest = tail;
        }
        Flag::Raised
    }
}

/// Compare UTF-8 `text` case-insensitively (Unicode `to_lowercase`) against pre-lowercased bytes without allocating.
fn str_eq_lower_bytes(text: &str, expected_lower: &[u8]) -> Flag {
    let mut cursor = LowerPrefixCursor {
        rest: expected_lower,
    };
    for ch in text.chars() {
        if cursor.strip_char(ch) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    if cursor.rest.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Compare `actual` case-insensitively against a pre-lowercased ASCII byte slice.
#[inline]
fn bytes_eq_ascii_lower(actual: &[u8], expected_lower_ascii: &[u8]) -> Flag {
    if actual.is_ascii() {
        if actual.eq_ignore_ascii_case(expected_lower_ascii) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    } else if let Ok(text) = std::str::from_utf8(actual) {
        str_eq_lower_bytes(text, expected_lower_ascii)
    } else {
        Flag::Lowered
    }
}

/// Evaluate a compiled fact predicate directly against raw borrowed UTF-8 bytes.
#[inline]
pub(super) fn check_fact_test_bytes(actual: &[u8], test: &CompiledFactTest) -> Flag {
    let matched = match &test.expected {
        CompiledFactConst::Number(_) => return Flag::Lowered,
        CompiledFactConst::Bytes(expected) => {
            return apply_ord(test.operator, actual.cmp(expected.as_ref()));
        }
        CompiledFactConst::ByteSet(set) => {
            set.iter().any(|entry| entry.as_ref() == actual) == (test.operator == Comparison::In)
        }
        CompiledFactConst::BytesCi(expected) => {
            (bytes_eq_ascii_lower(actual, expected.as_ref()) == Flag::Raised)
                == (test.operator == Comparison::Equal)
        }
        CompiledFactConst::ByteSetCi(set) => {
            if actual.is_ascii() {
                set.iter()
                    .any(|entry| actual.eq_ignore_ascii_case(entry.as_ref()))
                    == (test.operator == Comparison::In)
            } else {
                let hit = std::str::from_utf8(actual).is_ok_and(|text| {
                    set.iter()
                        .any(|entry| str_eq_lower_bytes(text, entry.as_ref()) == Flag::Raised)
                });
                hit == (test.operator == Comparison::In)
            }
        }
        CompiledFactConst::Regex(regex) => {
            (regex_is_match(regex, SourceBytes(actual)) == Flag::Raised)
                == (test.operator == Comparison::Matches)
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Evaluate a compiled fact predicate against a materialized `SyntaxValue`.
pub(super) fn check_fact_test(val: &SyntaxValue, test: &CompiledFactTest) -> Flag {
    match &test.expected {
        CompiledFactConst::Number(expected) => {
            check_fact_num(val, test.operator, KeyNum(*expected))
        }
        CompiledFactConst::Bytes(expected) => {
            check_fact_bytes(val, test.operator, SourceBytes(expected.as_ref()))
        }
        CompiledFactConst::ByteSet(_)
        | CompiledFactConst::BytesCi(_)
        | CompiledFactConst::ByteSetCi(_)
        | CompiledFactConst::Regex(_) => match val {
            SyntaxValue::Items(items) => {
                if items.iter().any(|item| {
                    let SyntaxItemKey::Text(item_text) = &item.key else {
                        return false;
                    };
                    check_fact_test_bytes(item_text.as_bytes(), test) == Flag::Raised
                }) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. } => match syntax_value_bytes(val) {
                FactBytes::Bytes(bytes) => check_fact_test_bytes(bytes, test),
                FactBytes::Absent => Flag::Lowered,
            },
        },
    }
}

/// Materialize a `BoundSlot` capture record from a VM register candidate.
#[inline]
pub(super) const fn make_bound_slot<N>(slot: Count, cand: Cand<N>) -> BoundSlot<N>
where
    N: Copy,
{
    match cand {
        Cand::Node { node, facts, fi } => BoundSlot {
            slot,
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            start: facts.span.start,
            end: facts.span.end,
            field_index: fi,
            node: DirectBoundNode::Node(node),
            anc_ref: AncKindsRef::None,
        },
        Cand::Token {
            owner, token, fi, ..
        } => BoundSlot {
            slot,
            id: NodeIdentity {
                start: token.span.start,
                end: token.span.end,
                kind: token.kind,
            },
            start: token.span.start,
            end: token.span.end,
            field_index: fi,
            node: DirectBoundNode::Token {
                owner: owner.node,
                token,
            },
            anc_ref: AncKindsRef::None,
        },
    }
}
