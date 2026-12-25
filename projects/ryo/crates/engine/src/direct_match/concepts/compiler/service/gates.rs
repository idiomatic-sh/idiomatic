//! Grammar descent bitmasks, required root needles, and compact per-clause fast gates.

use super::screening::{add_needle, byte_rarity};
use super::{DraftClause, flag, pos_seal};
use crate::direct_match::schema::{
    ClauseFastGate, CompiledCondition, CompiledFactConst, CompiledNeedle, CompiledRegex,
    CompiledShape, DescendBits, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDS_NEXT,
    FG_NEEDS_PREV, MaxByteOffset, OpSpellingFilter, RequiredNeedle,
};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, GrammarClosure, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchProperty, MatchValue, Navigation,
};

pub(super) fn shape_first_byte(shape: &CompiledShape) -> [u64; 2] {
    let mut fb = [u64::MAX; 2];
    for set in &shape.source_one_of {
        if set.is_empty() {
            return [0, 0];
        }
        let mut m = [0_u64; 2];
        let mut all_ascii = true;
        for w in set {
            match w.first().copied() {
                Some(b) if b < 128 => m[usize::from(b >> 6)] |= 1_u64 << (b & 63),
                _ => {
                    all_ascii = false;
                    break;
                }
            }
        }
        if all_ascii {
            fb[0] &= m[0];
            fb[1] &= m[1];
        }
    }
    for re in &shape.matches {
        if let CompiledRegex::StartsWith(p) = re
            && let Some(&b) = p.first()
            && b < 128
        {
            let mut m = [0_u64; 2];
            m[usize::from(b >> 6)] |= 1_u64 << (b & 63);
            fb[0] &= m[0];
            fb[1] &= m[1];
        }
    }
    for re in &shape.excludes {
        if let CompiledRegex::StartsWith(p) = re
            && p.len() == 1
            && p[0] < 128
        {
            let b = p[0];
            fb[usize::from(b >> 6)] &= !(1_u64 << (b & 63));
        }
    }
    for ft in &shape.fact_tests {
        if ft.property == SyntaxProperty::NumericExact
            && ft.operator == Comparison::Equal
            && matches!(ft.expected, CompiledFactConst::Number(0))
        {
            let mut m = [0_u64; 2];
            for b in (b'0'..=b'9').chain([b'.', b'+', b'-']) {
                m[usize::from(b >> 6)] |= 1_u64 << (b & 63);
            }
            fb[0] &= m[0];
            fb[1] &= m[1];
        }
    }
    fb
}

pub(super) fn extract_max_end(root: &CompiledShape, conds: &[CompiledCondition]) -> MaxByteOffset {
    let slot = match root.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(s) => s,
        CaptureMode::Local => return MaxByteOffset::Unbounded,
    };
    let mut best: Option<u32> = None;
    for c in conds {
        let lim = match (
            &c.condition.left,
            c.condition.comparison,
            &c.condition.right,
        ) {
            (
                MatchValue::Read(s, MatchProperty::End),
                Comparison::AtMost | Comparison::Equal,
                MatchValue::Number(n),
            ) if *s == slot => u32::try_from(i64::from(*n)).ok(),
            (MatchValue::Read(s, MatchProperty::End), Comparison::Less, MatchValue::Number(n))
                if *s == slot =>
            {
                i64::from(*n)
                    .checked_sub(1)
                    .and_then(|v| u32::try_from(v).ok())
            }
            (
                MatchValue::Number(n),
                Comparison::AtLeast | Comparison::Equal,
                MatchValue::Read(s, MatchProperty::End),
            ) if *s == slot => u32::try_from(i64::from(*n)).ok(),
            (
                MatchValue::Number(n),
                Comparison::Greater,
                MatchValue::Read(s, MatchProperty::End),
            ) if *s == slot => i64::from(*n)
                .checked_sub(1)
                .and_then(|v| u32::try_from(v).ok()),
            _ => None,
        };
        if let Some(v) = lim {
            best = Some(best.map_or(v, |p| p.min(v)));
        }
    }
    best.map_or(MaxByteOffset::Unbounded, |v| {
        MaxByteOffset::AtMost(Offset(v))
    })
}

pub(super) fn build_descent(
    grammar: &[GrammarClosure],
    max_k: Count,
    drafts: &mut [DraftClause],
) {
    fn skip(s: &mut CompiledShape, g: &[GrammarClosure]) {
        for e in &mut s.edges {
            if e.navigation == Navigation::Descendant
                && e.target.element == MatchElement::Node
                && !e.target.kinds.is_empty()
                && !g.is_empty()
            {
                let mut m = KindMask::empty();
                for it in g {
                    if usize::from(it.root) < 1024
                        && !it
                            .descendants
                            .iter()
                            .any(|&k| e.target.kinds.contains(&KindBits(k)))
                    {
                        m.insert(KindBits(it.root));
                    }
                }
                e.skip_descend_mask = m;
            }
            skip(&mut e.target, g);
        }
    }
    for d in drafts {
        let wild =
            d.root.kinds.is_empty() || d.root.element != MatchElement::Node || grammar.is_empty();
        let mut bits = DescendBits::default();
        for sl in 0..max_k.0.min(1024) {
            if (wild
                || grammar
                    .iter()
                    .find(|g| usize::from(g.root) == sl)
                    .is_none_or(|g| {
                        g.descendants
                            .iter()
                            .any(|&k| d.root.kinds.contains(&KindBits(k)))
                    }))
                && let Some(w) = bits.0.get_mut(sl >> 6_u32)
            {
                *w |= 1_u64 << (sl & 63);
            }
        }
        d.clause.descend_bits = bits;
        d.clause.descend_unknown = flag(wild || max_k.0 > 1024);
        skip(&mut d.root, grammar);
    }
}

pub(super) fn derive_needles_and_flags(root: &mut CompiledShape) -> (Flag, [u64; 2]) {
    fn collect(s: &CompiledShape, out: &mut Vec<RequiredNeedle>) {
        for n in &s.required_needles {
            add_needle(out, n.clone());
        }
        for set in &s.source_one_of {
            if !set.is_empty() && set.len() <= 6 && set.iter().all(|b| !b.is_empty()) {
                add_needle(
                    out,
                    RequiredNeedle::AnyOf(
                        set.iter()
                            .map(|b| CompiledNeedle::from_bytes(b.clone()))
                            .collect(),
                    ),
                );
            }
        }
        if let OpSpellingFilter::OneOf(set) = &s.op_spellings
            && !set.is_empty()
            && set.len() <= 6
            && set.iter().all(|b| !b.is_empty())
        {
            add_needle(
                out,
                RequiredNeedle::AnyOf(
                    set.iter()
                        .map(|b| CompiledNeedle::from_bytes(b.clone()))
                        .collect(),
                ),
            );
        }
        for ft in &s.fact_tests {
            if ft.property == SyntaxProperty::StaticName {
                let non_numeric = |b: &[u8]| !b.is_empty() && b.iter().any(|c| !c.is_ascii_digit());
                match (ft.operator, &ft.expected) {
                    (Comparison::Equal, CompiledFactConst::Bytes(b)) if non_numeric(b) => {
                        add_needle(
                            out,
                            RequiredNeedle::AnyOf(Box::new([
                                CompiledNeedle::from_bytes(b.clone()),
                                CompiledNeedle::from_bytes(b"\\".as_slice().into()),
                            ])),
                        );
                    }
                    (Comparison::In, CompiledFactConst::ByteSet(bs))
                        if !bs.is_empty() && bs.len() <= 5 && bs.iter().all(|b| non_numeric(b)) =>
                    {
                        let mut v: Vec<CompiledNeedle> = bs
                            .iter()
                            .map(|b| CompiledNeedle::from_bytes(b.clone()))
                            .collect();
                        v.push(CompiledNeedle::from_bytes(b"\\".as_slice().into()));
                        add_needle(out, RequiredNeedle::AnyOf(v.into_boxed_slice()));
                    }
                    _ => {}
                }
            }
        }
    }
    fn lift(s: &mut CompiledShape, out: &mut Vec<RequiredNeedle>) {
        let mut local = Vec::new();
        collect(s, &mut local);
        for e in &mut s.edges {
            if pos_seal(e.seal)
                && matches!(
                    e.navigation,
                    Navigation::Child | Navigation::Field(_) | Navigation::Descendant
                )
            {
                lift(&mut e.target, &mut local);
            } else {
                let mut sink = Vec::new();
                lift(&mut e.target, &mut sink);
            }
        }
        s.required_needles = local.clone().into_boxed_slice();
        for n in local {
            add_needle(out, n);
        }
    }
    let mut needles = Vec::new();
    let mut toks = Flag::Lowered;
    collect(root, &mut needles);
    for e in &mut root.edges {
        if pos_seal(e.seal)
            && matches!(
                e.navigation,
                Navigation::Child | Navigation::Field(_) | Navigation::Descendant
            )
        {
            lift(&mut e.target, &mut needles);
        } else {
            let mut sink = Vec::new();
            lift(&mut e.target, &mut sink);
        }
        if matches!(e.navigation, Navigation::Child | Navigation::Field(_))
            && e.target.element != MatchElement::Node
        {
            toks = Flag::Raised;
        }
    }
    root.required_needles = needles.into_boxed_slice();
    (toks, shape_first_byte(root))
}

fn pick_rarest_byte(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .copied()
        .filter(|&x| x != 0)
        .max_by_key(|&x| byte_rarity(x))
        .unwrap_or(0)
}

fn best_needle_pair(ps: &[CompiledNeedle]) -> Option<((u8, u8), (u8, u16))> {
    if ps.len() == 1 {
        let b = pick_rarest_byte(ps[0].as_bytes());
        return (b != 0).then_some(((b, 0), (2_u8, u16::from(byte_rarity(b)))));
    }
    if ps.len() < 2 || !ps.iter().all(|p| !p.as_bytes().is_empty()) {
        return None;
    }
    let common = ps[0]
        .as_bytes()
        .iter()
        .copied()
        .filter(|&b| b != 0 && ps[1..].iter().all(|p| p.as_bytes().contains(&b)))
        .max_by_key(|&b| byte_rarity(b));
    if let Some(b) = common {
        return Some(((b, 0), (2_u8, u16::from(byte_rarity(b)))));
    }
    let mut cands = Vec::new();
    if let Some(shortest) = ps.iter().min_by_key(|p| p.as_bytes().len()) {
        for &b in shortest.as_bytes() {
            if b != 0 && !cands.contains(&b) {
                cands.push(b);
            }
        }
    }
    for p in ps {
        for b in [pick_rarest_byte(p.as_bytes()), p.as_bytes()[0]] {
            if b != 0 && !cands.contains(&b) {
                cands.push(b);
            }
        }
    }
    let (mut cover, mut best_sc) = ((0_u8, 0_u8), 0_u16);
    for (i, &a) in cands.iter().enumerate() {
        for &b in &cands[i + 1..] {
            if ps
                .iter()
                .all(|p| p.as_bytes().contains(&a) || p.as_bytes().contains(&b))
            {
                let sc = u16::from(byte_rarity(a)) + u16::from(byte_rarity(b));
                if sc > best_sc {
                    best_sc = sc;
                    cover = (a, b);
                }
            }
        }
    }
    (cover.0 != 0).then_some((cover, (1_u8, best_sc)))
}

pub(super) fn compute_fast_gate(draft: &DraftClause, fully_text_indexed: Flag) -> ClauseFastGate {
    let root = &draft.root;
    let max_end = match draft.max_end {
        MaxByteOffset::AtMost(o) => o.0,
        MaxByteOffset::Unbounded => u32::MAX,
    };
    let mut min_len = 0_usize;
    for set in &root.source_one_of {
        if let Some(m) = set.iter().map(|b| b.len()).min() {
            min_len = min_len.max(m);
        }
    }
    for RequiredNeedle::AnyOf(ps) in &root.required_needles {
        if let Some(m) = ps.iter().map(|b| b.as_bytes().len()).min() {
            min_len = min_len.max(m);
        }
    }
    for re in &root.matches {
        min_len = min_len.max(re.min_len());
    }
    for ft in &root.fact_tests {
        if ft.property == SyntaxProperty::NumericExact
            && ft.operator == Comparison::Equal
            && matches!(ft.expected, CompiledFactConst::Number(0))
        {
            min_len = min_len.max(5);
        }
    }
    let (mut needle_a, mut needle_b, mut has_single) = (0_u8, 0_u8, false);
    if fully_text_indexed == Flag::Lowered {
        let mut best_rank = (0_u8, 0_u16);
        for RequiredNeedle::AnyOf(ps) in &root.required_needles {
            has_single |= ps.len() == 1;
            if let Some((cov, rank)) = best_needle_pair(ps)
                && rank > best_rank
            {
                best_rank = rank;
                needle_a = cov.0;
                needle_b = cov.1;
            }
        }
    }
    let mut flags = 0_u8;
    if max_end != u32::MAX {
        flags |= FG_HAS_MAX_END;
    }
    if draft.clause.first_byte != [u64::MAX; 2] && fully_text_indexed == Flag::Lowered {
        flags |= FG_HAS_FIRST_BYTE;
    }
    if has_single {
        flags |= FG_HAS_NEEDLES;
    }
    if root.requires_after == Flag::Raised {
        flags |= FG_NEEDS_PREV;
    }
    if root.requires_before == Flag::Raised {
        flags |= FG_NEEDS_NEXT;
    }
    ClauseFastGate {
        min_len: u16::try_from(min_len).unwrap_or(u16::MAX),
        needle_a,
        needle_b,
        flags,
        max_end,
    }
}
