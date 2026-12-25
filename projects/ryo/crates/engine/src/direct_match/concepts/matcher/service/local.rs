//! Local register predicate helpers, inline fact/join checks, and capture builders.

use super::super::types::Cand;
use crate::direct_match::schema::{
    BoundSlot, CompiledFactConst, CompiledFactTest, CompiledJoinTest, DirectBoundNode, JoinAffix,
    NodeIdentity, RequiredNeedle,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKey, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Count, NameText, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty};
use std::cmp::Ordering;

#[inline]
pub(super) fn apply_ord(op: Comparison, ord: Ordering) -> bool {
    match op {
        Comparison::Equal => ord == Ordering::Equal,
        Comparison::Unequal => ord != Ordering::Equal,
        Comparison::Less => ord == Ordering::Less,
        Comparison::Greater => ord == Ordering::Greater,
        Comparison::AtMost => ord != Ordering::Greater,
        Comparison::AtLeast => ord != Ordering::Less,
        _ => false,
    }
}

#[inline]
pub(super) fn needles_ok(needles: &[RequiredNeedle], hay: &[u8]) -> bool {
    for RequiredNeedle::AnyOf(ps) in needles {
        if !ps.iter().any(|p| p.is_in(hay)) {
            return false;
        }
    }
    true
}

#[inline]
pub(super) fn slice_of(src: &[u8], sp: ByteSpan) -> Result<&[u8], WalkError> {
    let (lo, hi) = (
        usize::try_from(sp.start.0).map_err(|_e| WalkError::Library)?,
        usize::try_from(sp.end.0).map_err(|_e| WalkError::Library)?,
    );
    src.get(lo..hi).ok_or(WalkError::Library)
}

#[inline]
pub(super) fn read_fact<T: SyntaxTreeServicePort>(
    tree: &T,
    cand: Cand<T::Node>,
    prop: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match cand {
        Cand::Node { node, .. } => tree.fact(node, prop),
        Cand::Token { owner, token, .. } => tree.token_fact(owner.node, token, prop),
    }
}

#[inline]
pub(super) fn check_fact_num(val: SyntaxValue, op: Comparison, expected: i64) -> bool {
    match val {
        SyntaxValue::Absent => false,
        SyntaxValue::Number(n) => apply_ord(op, i64::from(n).cmp(&expected)),
        SyntaxValue::Items(_) => false,
        SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::Text(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. } => apply_ord(op, Ordering::Greater),
    }
}

#[inline]
pub(super) fn check_fact_bytes(val: SyntaxValue, op: Comparison, expected: &[u8]) -> bool {
    match &val {
        SyntaxValue::Absent => false,
        SyntaxValue::Number(_) => apply_ord(op, Ordering::Less),
        SyntaxValue::Items(items) => items.iter().any(|item| {
            let SyntaxItemKey::Text(t) = &item.key else {
                return false;
            };
            apply_ord(op, t.as_bytes().cmp(expected))
        }),
        SyntaxValue::BindingState(v) => apply_ord(op, NameText::from(*v).0.as_bytes().cmp(expected)),
        SyntaxValue::BindingAccess(v) => {
            apply_ord(op, NameText::from(*v).0.as_bytes().cmp(expected))
        }
        SyntaxValue::PatternStatus(v) => {
            apply_ord(op, NameText::from(*v).0.as_bytes().cmp(expected))
        }
        SyntaxValue::Text(t) => apply_ord(op, t.as_bytes().cmp(expected)),
        SyntaxValue::Expression(_) | SyntaxValue::FloatOrder { .. } => {
            apply_ord(op, Ordering::Greater)
        }
    }
}

pub(super) fn check_fact_test(val: SyntaxValue, test: &CompiledFactTest) -> bool {
    match &test.expected {
        CompiledFactConst::Number(e) => check_fact_num(val, test.operator, *e),
        CompiledFactConst::Bytes(e) => check_fact_bytes(val, test.operator, e.as_ref()),
        CompiledFactConst::ByteSet(set) => match &val {
            SyntaxValue::Items(items) => items.iter().any(|item| {
                let SyntaxItemKey::Text(t) = &item.key else {
                    return false;
                };
                let b = t.as_bytes();
                set.iter().any(|v| v.as_ref() == b) == (test.operator == Comparison::In)
            }),
            _ => fact_bytes(&val).is_some_and(|b| {
                set.iter().any(|v| v.as_ref() == b) == (test.operator == Comparison::In)
            }),
        },
        CompiledFactConst::Regex(re) => match &val {
            SyntaxValue::Items(items) => items.iter().any(|item| {
                let SyntaxItemKey::Text(t) = &item.key else {
                    return false;
                };
                re.is_match(t.as_bytes()) == (test.operator == Comparison::Matches)
            }),
            _ => fact_bytes(&val)
                .is_some_and(|b| re.is_match(b) == (test.operator == Comparison::Matches)),
        },
    }
}

fn fact_bytes(val: &SyntaxValue) -> Option<&[u8]> {
    match val {
        SyntaxValue::BindingState(v) => Some(NameText::from(*v).0.as_bytes()),
        SyntaxValue::BindingAccess(v) => Some(NameText::from(*v).0.as_bytes()),
        SyntaxValue::PatternStatus(v) => Some(NameText::from(*v).0.as_bytes()),
        SyntaxValue::Text(t) => Some(t.as_bytes()),
        _ => None,
    }
}

enum JoinVal<'a> {
    Num(i64),
    Bytes(&'a [u8]),
    Compact(compact_str::CompactString),
    Expr(ExpressionKey),
}

fn from_join_fact(val: SyntaxValue) -> Option<JoinVal<'static>> {
    match val {
        SyntaxValue::Number(n) => Some(JoinVal::Num(i64::from(n))),
        SyntaxValue::Text(t) => Some(JoinVal::Compact(t)),
        SyntaxValue::BindingState(v) => Some(JoinVal::Bytes(NameText::from(v).0.as_bytes())),
        SyntaxValue::BindingAccess(v) => Some(JoinVal::Bytes(NameText::from(v).0.as_bytes())),
        SyntaxValue::PatternStatus(v) => Some(JoinVal::Bytes(NameText::from(v).0.as_bytes())),
        SyntaxValue::Expression(ek) => Some(JoinVal::Expr(ek)),
        _ => None,
    }
}

fn read_bound_join_val<'a, T: SyntaxTreeServicePort>(
    tree: &T,
    source: &'a [u8],
    slot: BoundSlot<T::Node>,
    prop: MatchProperty,
) -> Result<Option<JoinVal<'a>>, WalkError> {
    Ok(match prop {
        MatchProperty::Start => Some(JoinVal::Num(i64::from(slot.start.0))),
        MatchProperty::End => Some(JoinVal::Num(i64::from(slot.end.0))),
        MatchProperty::FieldIndex => i64::try_from(slot.field_index.0).ok().map(JoinVal::Num),
        MatchProperty::Text => Some(JoinVal::Bytes(slice_of(
            source,
            ByteSpan {
                start: slot.start,
                end: slot.end,
            },
        )?)),
        MatchProperty::Op => {
            let DirectBoundNode::Node(node) = slot.node else {
                return Ok(None);
            };
            let NodeOperator::Present { span: osp, .. } = tree.operator(node) else {
                return Ok(None);
            };
            Some(JoinVal::Bytes(slice_of(source, osp)?))
        }
        MatchProperty::Fact(fp) => {
            let val = match slot.node {
                DirectBoundNode::Node(node) => tree.fact(node, fp)?,
                DirectBoundNode::Token { owner, token } => tree.token_fact(owner, token, fp)?,
                DirectBoundNode::Leaf => SyntaxValue::Absent,
            };
            from_join_fact(val)
        }
        _ => None,
    })
}

pub(super) fn check_join<T: SyntaxTreeServicePort>(
    tree: &T,
    source: &[u8],
    slots: &[BoundSlot<T::Node>],
    cand: Cand<T::Node>,
    jt: &CompiledJoinTest,
) -> Result<bool, WalkError> {
    let Some(other) = slots.iter().find(|s| s.slot == jt.other_slot).copied() else {
        return Ok(false);
    };
    let (sp, fi) = match cand {
        Cand::Node { facts, fi, .. } => (facts.span, fi),
        Cand::Token { token, fi, .. } => (token.span, fi),
    };
    let lv = match jt.self_prop {
        MatchProperty::Start => Some(JoinVal::Num(i64::from(sp.start.0))),
        MatchProperty::End => Some(JoinVal::Num(i64::from(sp.end.0))),
        MatchProperty::FieldIndex => i64::try_from(fi.0).ok().map(JoinVal::Num),
        MatchProperty::Text => Some(JoinVal::Bytes(slice_of(source, sp)?)),
        MatchProperty::Op => {
            let Cand::Node { node, .. } = cand else {
                return Ok(false);
            };
            let NodeOperator::Present { span: osp, .. } = tree.operator(node) else {
                return Ok(false);
            };
            Some(JoinVal::Bytes(slice_of(source, osp)?))
        }
        MatchProperty::Fact(fp) => from_join_fact(read_fact(tree, cand, fp)?),
        _ => None,
    };
    let (Some(lv), Some(rv)) = (lv, read_bound_join_val(tree, source, other, jt.other_prop)?)
    else {
        return Ok(false);
    };
    fn apply_affix<'a>(b: &'a [u8], affix: &JoinAffix) -> &'a [u8] {
        match affix {
            JoinAffix::None => b,
            JoinAffix::StripPrefix(p) => b.strip_prefix(p.as_ref()).unwrap_or(b),
            JoinAffix::StripSuffix(s) => b.strip_suffix(s.as_ref()).unwrap_or(b),
        }
    }
    let ord = match (&lv, &rv) {
        (JoinVal::Num(a), JoinVal::Num(b)) => a.cmp(b),
        (JoinVal::Bytes(a), JoinVal::Bytes(b)) => {
            apply_affix(a, &jt.self_affix).cmp(apply_affix(b, &jt.other_affix))
        }
        (JoinVal::Compact(a), JoinVal::Compact(b)) => {
            apply_affix(a.as_bytes(), &jt.self_affix)
                .cmp(apply_affix(b.as_bytes(), &jt.other_affix))
        }
        (JoinVal::Bytes(a), JoinVal::Compact(b)) => {
            apply_affix(a, &jt.self_affix).cmp(apply_affix(b.as_bytes(), &jt.other_affix))
        }
        (JoinVal::Compact(a), JoinVal::Bytes(b)) => {
            apply_affix(a.as_bytes(), &jt.self_affix).cmp(apply_affix(b, &jt.other_affix))
        }
        (JoinVal::Expr(a), JoinVal::Expr(b)) => {
            if Compatibility::from((a, b)) == Compatibility::Compatible {
                Ordering::Equal
            } else {
                a.cmp(b)
            }
        }
        (JoinVal::Num(_), _) => Ordering::Less,
        (_, JoinVal::Num(_)) => Ordering::Greater,
        (JoinVal::Bytes(_) | JoinVal::Compact(_), JoinVal::Expr(_)) => Ordering::Less,
        (JoinVal::Expr(_), JoinVal::Bytes(_) | JoinVal::Compact(_)) => Ordering::Greater,
    };
    Ok(apply_ord(jt.operator, ord))
}

#[inline]
pub(super) fn escape_pair_next_len(
    hay: &[u8],
    after_lead: usize,
    ascii: &[u64; 2],
    unicode: &[(char, char)],
) -> Option<usize> {
    let b = *hay.get(after_lead)?;
    if b < 128 {
        ((ascii[usize::from(b >> 6)] & (1_u64 << (b & 63))) != 0).then_some(1)
    } else {
        let rest = std::str::from_utf8(hay.get(after_lead..)?).ok()?;
        let ch = rest.chars().next()?;
        unicode
            .iter()
            .any(|&(lo, hi)| ch >= lo && ch <= hi)
            .then(|| ch.len_utf8())
    }
}

pub(super) fn escape_pair_has_match(
    hay: &[u8],
    lead: u8,
    skip_ascii: &[u64; 2],
    cap_ascii: &[u64; 2],
    skip_unicode: &[(char, char)],
    cap_unicode: &[(char, char)],
) -> bool {
    let mut pos = 0_usize;
    while let Some(rel) = memchr::memchr(lead, &hay[pos..]) {
        let next = pos + rel + 1;
        if let Some(len) = escape_pair_next_len(hay, next, skip_ascii, skip_unicode) {
            pos = next + len;
        } else if escape_pair_next_len(hay, next, cap_ascii, cap_unicode).is_some() {
            return true;
        } else {
            pos = next;
        }
    }
    false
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
        },
    }
}
