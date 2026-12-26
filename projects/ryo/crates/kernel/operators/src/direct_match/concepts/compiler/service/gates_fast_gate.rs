//! Compact per-clause pre-matcher fast gate derivation (`ClauseFastGate`).

use super::super::types::{
    ByteSliceRef, CompilerByte, CostBucket, DraftClause, KindCodeKey, NeedleBytes, NeedlePairChoice,
    NeedlePairRank,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, CompiledFactConst, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::schema::{
    FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDS_NEXT, FG_NEEDS_PREV, MaxByteOffset,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

fn pick_rarest_byte(bytes: ByteSliceRef<'_>) -> CompilerByte {
    bytes
        .0
        .iter()
        .copied()
        .filter(|&x| x != 0)
        .max_by_key(|&x| classify::byte_rarity(CompilerByte(x)))
        .map_or(CompilerByte(0), CompilerByte)
}

fn best_needle_pair(ps: &[CompiledNeedle]) -> NeedlePairChoice {
    if ps.len() == 1 {
        let b = pick_rarest_byte(ByteSliceRef(ps[0].as_ref()));
        return if b.0 != 0 {
            NeedlePairChoice::Pair {
                bytes: NeedleBytes {
                    a: b,
                    b: CompilerByte(0),
                },
                rank: NeedlePairRank {
                    kind: CostBucket(2),
                    score: KindCodeKey(u16::from(classify::byte_rarity(b).0)),
                },
            }
        } else {
            NeedlePairChoice::Absent
        };
    }
    if ps.len() < 2 || !ps.iter().all(|p| !p.as_ref().is_empty()) {
        return NeedlePairChoice::Absent;
    }
    let common = ps[0]
        .as_ref()
        .iter()
        .copied()
        .filter(|&b| b != 0 && ps[1..].iter().all(|p| p.as_ref().contains(&b)))
        .max_by_key(|&b| classify::byte_rarity(CompilerByte(b)));
    if let Some(b) = common {
        return NeedlePairChoice::Pair {
            bytes: NeedleBytes {
                a: CompilerByte(b),
                b: CompilerByte(0),
            },
            rank: NeedlePairRank {
                kind: CostBucket(2),
                score: KindCodeKey(u16::from(classify::byte_rarity(CompilerByte(b)).0)),
            },
        };
    }
    let mut cands = Vec::new();
    if let Some(shortest) = ps.iter().min_by_key(|p| p.as_ref().len()) {
        for &b in shortest.as_ref() {
            if b != 0 && !cands.contains(&b) {
                cands.push(b);
            }
        }
    }
    for p in ps {
        for b in [
            pick_rarest_byte(ByteSliceRef(p.as_ref())).0,
            p.as_ref()[0],
        ] {
            if b != 0 && !cands.contains(&b) {
                cands.push(b);
            }
        }
    }
    let mut cover = NeedleBytes {
        a: CompilerByte(0),
        b: CompilerByte(0),
    };
    let mut best_sc = 0_u16;
    for (i, &a) in cands.iter().enumerate() {
        for &b in &cands[i + 1..] {
            if ps
                .iter()
                .all(|p| p.as_ref().contains(&a) || p.as_ref().contains(&b))
            {
                let sc = u16::from(classify::byte_rarity(CompilerByte(a)).0)
                    + u16::from(classify::byte_rarity(CompilerByte(b)).0);
                if sc > best_sc {
                    best_sc = sc;
                    cover = NeedleBytes {
                        a: CompilerByte(a),
                        b: CompilerByte(b),
                    };
                }
            }
        }
    }
    if cover.a.0 != 0 {
        NeedlePairChoice::Pair {
            bytes: cover,
            rank: NeedlePairRank {
                kind: CostBucket(1),
                score: KindCodeKey(best_sc),
            },
        }
    } else {
        NeedlePairChoice::Absent
    }
}

pub(super) fn compute_fast_gate(
    draft: &DraftClause,
    fully_text_indexed: Flag,
) -> ClauseFastGate {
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
        if let Some(m) = ps.iter().map(|b| b.as_ref().len()).min() {
            min_len = min_len.max(m);
        }
    }
    for re in &root.matches {
        min_len = min_len.max(match re {
            CompiledRegex::StartsWith(p) => p.len(),
            CompiledRegex::EndsWith(s) => s.len(),
            CompiledRegex::ExactOneOf(set) => set.iter().map(|w| w.len()).min().unwrap_or(0),
            CompiledRegex::SingleByteClass(_) => 1,
            CompiledRegex::Full { min_len, .. } => *min_len,
        });
    }
    for ft in &root.fact_tests {
        if ft.property == SyntaxProperty::NumericExact
            && ft.operator == Comparison::Equal
            && matches!(ft.expected, CompiledFactConst::Number(0))
        {
            min_len = min_len.max(5);
        } else if ft.property == SyntaxProperty::StaticName
            && ft.operator == Comparison::Equal
            && let CompiledFactConst::Bytes(b) = &ft.expected
            && b.is_ascii()
            && !b.is_empty()
            && b.iter().any(|c| !c.is_ascii_digit())
        {
            min_len = min_len.max(b.len());
        }
    }
    let (mut needle_a, mut needle_b, mut has_needles) = (0_u8, 0_u8, false);
    if fully_text_indexed == Flag::Lowered {
        let mut best_rank = NeedlePairRank {
            kind: CostBucket(0),
            score: KindCodeKey(0),
        };
        for RequiredNeedle::AnyOf(ps) in &root.required_needles {
            has_needles = true;
            if let NeedlePairChoice::Pair { bytes, rank } = best_needle_pair(ps)
                && rank > best_rank
            {
                best_rank = rank;
                needle_a = bytes.a.0;
                needle_b = bytes.b.0;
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
    if has_needles {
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
