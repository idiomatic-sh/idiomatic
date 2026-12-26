//! Pure local register predicate helpers, inline fact checks, and capture builders.

use super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::types::{Cand, KeyNum};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, InlineKinds, JoinAffix,
    KIND_WILDCARD, KindFilter, KindSpec, RequiredNeedle,
};
use crate::direct_match::schema::{
    AncKindsRef, BoundSlot, DirectBoundNode, FactBytes, MatcherTiming, NodeIdentity, SourceBytes,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKey, SyntaxItemKey, SyntaxValue,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits, NameText};
use ryo_plan::pattern_plan::types::Comparison;
use std::cmp::Ordering;

#[inline]
pub(super) const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        _ => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
pub(super) fn slice_of(src: SourceBytes<'_>, sp: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let lo = usize::try_from(sp.start.0).map_err(|_| WalkError::Library)?;
    let hi = usize::try_from(sp.end.0).map_err(|_| WalkError::Library)?;
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

#[inline]
pub(super) const fn timing_is_active(t: &MatcherTiming<'_>) -> Flag {
    match t {
        MatcherTiming::Unobserved => Flag::Lowered,
        MatcherTiming::Active(_) => Flag::Raised,
    }
}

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

#[inline]
pub(super) fn kind_filter_matches(filter: &KindFilter, kind: KindBits) -> Flag {
    let matched = match filter {
        KindFilter::Any => true,
        KindFilter::One(a) => kind == *a,
        KindFilter::Two(a, b) => kind == *a || kind == *b,
        KindFilter::Mask(m) => m[kind] == Flag::Raised,
        KindFilter::List(ls) => ls.contains(&kind),
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
pub(super) fn kind_spec_matches(spec: KindSpec<'_>, kind: KindBits) -> Flag {
    match spec {
        KindSpec::Inline(inline) => inline_kinds_matches(inline, kind),
        KindSpec::General(filter) => kind_filter_matches(filter, kind),
    }
}

#[inline]
pub(super) fn cand_matches_kind<N: Copy>(cand: Cand<N>, kinds: &KindFilter) -> Flag {
    match cand {
        Cand::Node { facts, .. } => kind_filter_matches(kinds, facts.kind),
        Cand::Token { token, .. } => kind_filter_matches(kinds, token.kind),
    }
}

#[inline]
pub(super) fn needle_is_in(needle: &CompiledNeedle, hay: SourceBytes<'_>) -> Flag {
    let matched = match needle {
        CompiledNeedle::Empty => true,
        CompiledNeedle::Byte(b) => memchr::memchr(*b, hay.0).is_some(),
        CompiledNeedle::NonAscii => !hay.0.is_ascii(),
        CompiledNeedle::Finder(_, f) => f.find(hay.0).is_some(),
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
pub(super) fn regex_is_match(re: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let matched = match re {
        CompiledRegex::StartsWith(p) => hay.0.starts_with(p),
        CompiledRegex::EndsWith(s) => hay.0.ends_with(s),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|w| w.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            hay.0.len() == 1
                && hay.0[0] < ASCII_LIMIT
                && (mask[usize::from(hay.0[0] >> WORD_SHIFT)]
                    & (1_u64 << (hay.0[0] & WORD_MASK)))
                    != 0
        }
        CompiledRegex::Full { regex, .. } => regex.is_match(hay.0),
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
pub(super) fn apply_join_affix<'a>(affix: &JoinAffix, bytes: SourceBytes<'a>) -> SourceBytes<'a> {
    match affix {
        JoinAffix::None | JoinAffix::Add(_) => bytes,
        JoinAffix::StripPrefix(p) => {
            SourceBytes(bytes.0.strip_prefix(p.as_ref()).unwrap_or(bytes.0))
        }
        JoinAffix::StripSuffix(s) => {
            SourceBytes(bytes.0.strip_suffix(s.as_ref()).unwrap_or(bytes.0))
        }
    }
}

#[inline]
pub(super) fn syntax_value_bytes(val: &SyntaxValue) -> FactBytes<'_> {
    match val {
        SyntaxValue::BindingState(v) => FactBytes::Bytes(NameText::from(*v).0.as_bytes()),
        SyntaxValue::BindingAccess(v) => FactBytes::Bytes(NameText::from(*v).0.as_bytes()),
        SyntaxValue::PatternStatus(v) => FactBytes::Bytes(NameText::from(*v).0.as_bytes()),
        SyntaxValue::Text(t) => FactBytes::Bytes(t.as_bytes()),
        _ => FactBytes::Absent,
    }
}

#[inline]
pub(super) fn compare_expr_keys(a: &ExpressionKey, b: &ExpressionKey) -> Ordering {
    if Compatibility::from((a, b)) == Compatibility::Compatible {
        Ordering::Equal
    } else {
        a.cmp(b)
    }
}

#[inline]
pub(super) fn ensure_line_starts<'a>(
    src: SourceBytes<'_>,
    ls: &'a mut Vec<Count>,
) -> &'a [Count] {
    if ls.is_empty() {
        ls.push(Count(0));
        let mut next_allowed = 0_usize;
        for i in memchr::memchr2_iter(b'\n', b'\r', src.0) {
            if i < next_allowed {
                continue;
            }
            next_allowed = if src.0[i] == b'\r' && src.0.get(i + 1) == Some(&b'\n') {
                i + 2
            } else {
                i + 1
            };
            ls.push(Count(next_allowed));
        }
    }
    ls
}

#[inline]
pub(super) fn needles_ok(needles: &[RequiredNeedle], hay: SourceBytes<'_>) -> Flag {
    for RequiredNeedle::AnyOf(ps) in needles {
        if !ps.iter().any(|p| needle_is_in(p, hay) == Flag::Raised) {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

#[inline]
pub(super) fn check_fact_num(val: SyntaxValue, op: Comparison, expected: KeyNum) -> Flag {
    match val {
        SyntaxValue::Absent | SyntaxValue::Items(_) => Flag::Lowered,
        SyntaxValue::Number(n) => apply_ord(op, i64::from(n).cmp(&expected.0)),
        SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::Text(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. } => apply_ord(op, Ordering::Greater),
    }
}

#[inline]
pub(super) fn check_fact_bytes(
    val: SyntaxValue,
    op: Comparison,
    expected: SourceBytes<'_>,
) -> Flag {
    match &val {
        SyntaxValue::Absent => Flag::Lowered,
        SyntaxValue::Number(_) => apply_ord(op, Ordering::Less),
        SyntaxValue::Items(items) => {
            if items.iter().any(|item| {
                let SyntaxItemKey::Text(t) = &item.key else {
                    return false;
                };
                apply_ord(op, t.as_bytes().cmp(expected.0)) == Flag::Raised
            }) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        _ => match syntax_value_bytes(&val) {
            FactBytes::Bytes(b) => apply_ord(op, b.cmp(expected.0)),
            FactBytes::Absent => apply_ord(op, Ordering::Greater),
        },
    }
}

pub(super) fn check_fact_test(val: SyntaxValue, test: &CompiledFactTest) -> Flag {
    match &test.expected {
        CompiledFactConst::Number(e) => check_fact_num(val, test.operator, KeyNum(*e)),
        CompiledFactConst::Bytes(e) => {
            check_fact_bytes(val, test.operator, SourceBytes(e.as_ref()))
        }
        CompiledFactConst::ByteSet(set) => {
            let matched = match &val {
                SyntaxValue::Items(items) => items.iter().any(|item| {
                    let SyntaxItemKey::Text(t) = &item.key else {
                        return false;
                    };
                    let b = t.as_bytes();
                    set.iter().any(|v| v.as_ref() == b) == (test.operator == Comparison::In)
                }),
                _ => match syntax_value_bytes(&val) {
                    FactBytes::Bytes(b) => {
                        set.iter().any(|v| v.as_ref() == b) == (test.operator == Comparison::In)
                    }
                    FactBytes::Absent => false,
                },
            };
            if matched { Flag::Raised } else { Flag::Lowered }
        }
        CompiledFactConst::Regex(re) => {
            let matched = match &val {
                SyntaxValue::Items(items) => items.iter().any(|item| {
                    let SyntaxItemKey::Text(t) = &item.key else {
                        return false;
                    };
                    (regex_is_match(re, SourceBytes(t.as_bytes())) == Flag::Raised)
                        == (test.operator == Comparison::Matches)
                }),
                _ => match syntax_value_bytes(&val) {
                    FactBytes::Bytes(b) => {
                        (regex_is_match(re, SourceBytes(b)) == Flag::Raised)
                            == (test.operator == Comparison::Matches)
                    }
                    FactBytes::Absent => false,
                },
            };
            if matched { Flag::Raised } else { Flag::Lowered }
        }
    }
}

#[inline]
pub(super) const fn make_bound_slot<N: Copy>(slot: Count, cand: Cand<N>) -> BoundSlot<N> {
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
