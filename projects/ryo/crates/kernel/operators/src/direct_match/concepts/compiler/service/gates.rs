//! Grammar descent bitmasks, first-byte masks, max-end bounds, and required root needles.

use super::super::constants::{
    ASCII_LIMIT, BACKSLASH_BYTES, KIND_MASK_BITS, WORD_MASK, WORD_SHIFT,
};
use super::super::types::{
    ByteSliceRef, CompilerStr, DraftClause, FirstByteMask, NeedlesAndMask,
};
use super::{classify, regex_opt};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledNeedle, CompiledRegex, OpSpellingFilter, RequiredNeedle,
};
use crate::direct_match::schema::{CompiledCondition, CompiledShape, DescendBits, MaxByteOffset};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, GrammarClosure, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, LineSpatialFilter, MatchElement, MatchProperty, MatchValue, Navigation,
};

pub(super) fn shape_first_byte(shape: &CompiledShape) -> FirstByteMask {
    let mut fb = [u64::MAX; 2];
    for set in &shape.source_one_of {
        if set.is_empty() {
            return FirstByteMask([0, 0]);
        }
        let mut m = [0_u64; 2];
        let mut all_ascii = true;
        for w in set {
            match w.first().copied() {
                Some(b) if b < ASCII_LIMIT => {
                    m[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                }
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
        match re {
            CompiledRegex::StartsWith(p) => {
                if let Some(&b) = p.first()
                    && b < ASCII_LIMIT
                {
                    let mut m = [0_u64; 2];
                    m[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                    fb[0] &= m[0];
                    fb[1] &= m[1];
                }
            }
            CompiledRegex::SingleByteClass(m) => {
                fb[0] &= m[0];
                fb[1] &= m[1];
            }
            CompiledRegex::ExactOneOf(alts) => {
                if !alts.is_empty() {
                    let mut m = [0_u64; 2];
                    let mut all_ascii = true;
                    for a in alts {
                        match a.first().copied() {
                            Some(b) if b < ASCII_LIMIT => {
                                m[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                            }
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
            }
            CompiledRegex::Full { regex, .. } => {
                let m = regex_opt::anchored_first_bytes(CompilerStr(regex.as_str()));
                fb[0] &= m.0[0];
                fb[1] &= m.0[1];
            }
            CompiledRegex::EndsWith(_) => {}
        }
    }
    for re in &shape.excludes {
        if let CompiledRegex::StartsWith(p) = re
            && p.len() == 1
            && p[0] < ASCII_LIMIT
        {
            let b = p[0];
            fb[usize::from(b >> WORD_SHIFT)] &= !(1_u64 << (b & WORD_MASK));
        }
    }
    for ft in &shape.fact_tests {
        if ft.property == SyntaxProperty::NumericExact
            && ft.operator == Comparison::Equal
            && matches!(ft.expected, CompiledFactConst::Number(0))
        {
            let mut m = [0_u64; 2];
            for b in (b'0'..=b'9').chain([b'.', b'+', b'-']) {
                m[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
            }
            fb[0] &= m[0];
            fb[1] &= m[1];
        }
    }
    FirstByteMask(fb)
}

pub(super) fn extract_max_end(root: &CompiledShape, conds: &[CompiledCondition]) -> MaxByteOffset {
    let slot = match root.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(s) => s,
        CaptureMode::Local => return MaxByteOffset::Unbounded,
    };
    let mut best = MaxByteOffset::Unbounded;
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
            ) if *s == slot => match u32::try_from(i64::from(*n)) {
                Ok(v) => Some(v),
                Err(_) => None,
            },
            (MatchValue::Read(s, MatchProperty::End), Comparison::Less, MatchValue::Number(n))
                if *s == slot =>
            {
                i64::from(*n)
                    .checked_sub(1)
                    .and_then(|v| match u32::try_from(v) {
                        Ok(x) => Some(x),
                        Err(_) => None,
                    })
            }
            (
                MatchValue::Number(n),
                Comparison::AtLeast | Comparison::Equal,
                MatchValue::Read(s, MatchProperty::End),
            ) if *s == slot => match u32::try_from(i64::from(*n)) {
                Ok(v) => Some(v),
                Err(_) => None,
            },
            (
                MatchValue::Number(n),
                Comparison::Greater,
                MatchValue::Read(s, MatchProperty::End),
            ) if *s == slot => i64::from(*n)
                .checked_sub(1)
                .and_then(|v| match u32::try_from(v) {
                    Ok(x) => Some(x),
                    Err(_) => None,
                }),
            _ => None,
        };
        if let Some(v) = lim {
            best = match best {
                MaxByteOffset::Unbounded => MaxByteOffset::AtMost(Offset(v)),
                MaxByteOffset::AtMost(prev) => MaxByteOffset::AtMost(Offset(prev.0.min(v))),
            };
        }
    }
    best
}

fn fill_skip_masks(s: &mut CompiledShape, g: &[GrammarClosure]) {
    for e in &mut s.edges {
        if e.navigation == Navigation::Descendant
            && e.target.element == MatchElement::Node
            && !e.target.kinds.is_empty()
            && !g.is_empty()
        {
            let mut m = KindMask::default();
            for it in g {
                if usize::from(it.root) < KIND_MASK_BITS
                    && !it
                        .descendants
                        .iter()
                        .any(|&k| e.target.kinds.contains(&KindBits(k)))
                {
                    m.extend([KindBits(it.root)]);
                }
            }
            e.skip_descend_mask = m;
        }
        fill_skip_masks(&mut e.target, g);
    }
}

pub(super) fn build_descent(
    grammar: &[GrammarClosure],
    max_k: Count,
    drafts: &mut [DraftClause],
) {
    for d in drafts {
        let spatial_kinds: &[KindBits] = match &d.clause.line_spatial {
            LineSpatialFilter::Outside(ks) | LineSpatialFilter::Inside(ks) => ks.as_slice(),
            LineSpatialFilter::Any => &[],
        };
        if d.root.element == MatchElement::Line && spatial_kinds.is_empty() {
            d.clause.descend_bits = DescendBits::default();
            d.clause.descend_unknown = Flag::Lowered;
            fill_skip_masks(&mut d.root, grammar);
            continue;
        }
        let target_kinds: &[KindBits] = if d.root.element == MatchElement::Line {
            spatial_kinds
        } else {
            &d.root.kinds
        };
        let wild = target_kinds.is_empty()
            || !matches!(d.root.element, MatchElement::Node | MatchElement::Line)
            || grammar.is_empty();
        let mut bits = DescendBits::default();
        for sl in 0..KIND_MASK_BITS {
            if (wild
                || grammar
                    .iter()
                    .find(|g| usize::from(g.root) == sl)
                    .is_none_or(|g| {
                        g.descendants
                            .iter()
                            .any(|&k| target_kinds.contains(&KindBits(k)))
                    }))
                && let Some(w) = bits.0.get_mut(sl >> u32::from(WORD_SHIFT))
            {
                *w |= 1_u64 << (sl & usize::from(WORD_MASK));
            }
        }
        d.clause.descend_bits = bits;
        d.clause.descend_unknown = if wild || max_k.0 > KIND_MASK_BITS {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        fill_skip_masks(&mut d.root, grammar);
    }
}

fn collect_shape_needles(s: &CompiledShape, out: &mut Vec<RequiredNeedle>) {
    for n in &s.required_needles {
        classify::add_needle(out, n.clone());
    }
    for set in &s.source_one_of {
        if !set.is_empty() && set.len() <= 6 && set.iter().all(|b| !b.is_empty()) {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(
                    set.iter()
                        .map(|b| CompiledNeedle::from(b.clone()))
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
        classify::add_needle(
            out,
            RequiredNeedle::AnyOf(
                set.iter()
                    .map(|b| CompiledNeedle::from(b.clone()))
                    .collect(),
            ),
        );
    }
    for ft in &s.fact_tests {
        if ft.property == SyntaxProperty::StaticName {
            let case_invariant = |b: ByteSliceRef<'_>| {
                !b.0.is_empty()
                    && b.0.iter().any(|c| !c.is_ascii_digit())
                    && !b.0.iter().any(u8::is_ascii_alphabetic)
            };
            match (ft.operator, &ft.expected) {
                (Comparison::Equal, CompiledFactConst::Bytes(b))
                    if case_invariant(ByteSliceRef(b)) =>
                {
                    let v = [
                        CompiledNeedle::from(b.clone()),
                        CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)),
                        CompiledNeedle::NonAscii,
                    ];
                    classify::add_needle(out, RequiredNeedle::AnyOf(v.into()));
                }
                (Comparison::In, CompiledFactConst::ByteSet(bs))
                    if !bs.is_empty()
                        && bs.len() <= 5
                        && bs.iter().all(|b| case_invariant(ByteSliceRef(b))) =>
                {
                    let mut v: Vec<CompiledNeedle> = bs
                        .iter()
                        .map(|b| CompiledNeedle::from(b.clone()))
                        .collect();
                    v.push(CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)));
                    v.push(CompiledNeedle::NonAscii);
                    classify::add_needle(out, RequiredNeedle::AnyOf(v.into_boxed_slice()));
                }
                _ => {}
            }
        }
    }
}

fn lift_needles(s: &mut CompiledShape, out: &mut Vec<RequiredNeedle>) {
    let mut local = Vec::new();
    collect_shape_needles(s, &mut local);
    for e in &mut s.edges {
        if classify::pos_seal(e.seal) == Flag::Raised
            && matches!(
                e.navigation,
                Navigation::Child | Navigation::Field(_) | Navigation::Descendant
            )
        {
            lift_needles(&mut e.target, &mut local);
        } else {
            let mut sink = Vec::new();
            lift_needles(&mut e.target, &mut sink);
        }
    }
    s.required_needles = local.clone().into_boxed_slice();
    for n in local {
        classify::add_needle(out, n);
    }
}

pub(super) fn derive_needles_and_flags(root: &mut CompiledShape) -> NeedlesAndMask {
    let mut needles = Vec::new();
    let mut toks = Flag::Lowered;
    collect_shape_needles(root, &mut needles);
    for e in &mut root.edges {
        if classify::pos_seal(e.seal) == Flag::Raised
            && matches!(
                e.navigation,
                Navigation::Child | Navigation::Field(_) | Navigation::Descendant
            )
        {
            lift_needles(&mut e.target, &mut needles);
        } else {
            let mut sink = Vec::new();
            lift_needles(&mut e.target, &mut sink);
        }
        if matches!(e.navigation, Navigation::Child | Navigation::Field(_))
            && e.target.element != MatchElement::Node
        {
            toks = Flag::Raised;
        }
    }
    root.required_needles = needles.into_boxed_slice();
    NeedlesAndMask {
        root_needs_tokens: toks,
        first_byte: shape_first_byte(root),
    }
}
