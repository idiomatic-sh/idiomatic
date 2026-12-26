//! Pre-parse literal screening, Aho-Corasick chunking, and screen compaction.

use super::super::constants::{
    BACKSLASH_BYTES, CHUNK_SIZE, ESCAPE_PREFIX, MAX_LITERAL_GROUPS, NON_ASCII_MARKER, QUAL_DEFAULT,
    QUAL_SEP, TARGET_STRING, TARGET_TEMPLATE, WORD_MASK, WORD_SHIFT,
};
use super::super::types::{
    ByteBox, ByteSliceRef, ChunkItem, CompilerByte, GroupScore, QualScreenWord, RarityScore,
    RegexScreenSpec, ScreenRemap, WordSlice,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::CompiledFactConst;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CompiledClause, CompiledShape, LiteralChunk, LiteralScreen, NonAsciiScreen, ScreenId,
};
use aho_corasick::{AhoCorasick, MatchKind};
use memchr::memmem::Finder;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_table::table::types::Count;

fn is_high_value_screen_word(b: ByteSliceRef<'_>) -> Flag {
    let ok_chars = b
        .0
        .iter()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'<' | b'/' | b'\\'));
    let ok_len = b.0.len() >= 4
        || (b.0.len() == 3 && b.0.iter().any(u8::is_ascii_uppercase))
        || (b.0.len() >= 2
            && b.0
                .iter()
                .any(|c| matches!(c, b'_' | b'$' | b'<' | b'/' | b'\\')));
    if ok_chars && ok_len {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn screen_words(
    words: WordSlice<'_>,
    needles: &mut Vec<ByteBox>,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    if words.0.is_empty()
        || words.0.len() > 8
        || !words
            .0
            .iter()
            .all(|b| is_high_value_screen_word(ByteSliceRef(b.as_ref())) == Flag::Raised)
    {
        return;
    }
    push_screen_group(words, needles, groups);
}

fn push_screen_group(
    words: WordSlice<'_>,
    needles: &mut Vec<ByteBox>,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    let g: Box<[ScreenId]> = words
        .0
        .iter()
        .map(|b| {
            needles
                .iter()
                .position(|x| x.0.as_ref() == b.as_ref())
                .map_or_else(
                    || {
                        needles.push(ByteBox(b.clone()));
                        ScreenId(needles.len() - 1)
                    },
                    ScreenId,
                )
        })
        .collect();
    if !groups.iter().any(|x| x.as_ref() == g.as_ref()) {
        groups.push(g);
    }
}

fn ok_ident(b: ByteSliceRef<'_>) -> Flag {
    let ok = (b.0.len() >= 6 || (b.0.len() >= 4 && b.0.iter().any(u8::is_ascii_uppercase)))
        && b.0.iter().any(|c| !c.is_ascii_digit())
        && b.0
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'));
    if ok { Flag::Raised } else { Flag::Lowered }
}

fn ok_target(b: ByteSliceRef<'_>) -> Flag {
    if ok_ident(b) == Flag::Raised && b.0 != TARGET_STRING && b.0 != TARGET_TEMPLATE {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn qual_screen_word(b: ByteSliceRef<'_>) -> QualScreenWord<'_> {
    let raw = b.0;
    let (first, last) = if let Some(pos) = raw.windows(2).position(|w| w == QUAL_SEP) {
        let rpos = raw.windows(2).rposition(|w| w == QUAL_SEP).unwrap_or(pos);
        (&raw[..pos], &raw[rpos + 2..])
    } else if let Some(pos) = raw.iter().position(|&c| c == b'.') {
        let rpos = raw.iter().rposition(|&c| c == b'.').unwrap_or(pos);
        (&raw[..pos], &raw[rpos + 1..])
    } else if let Some(pos) = raw.iter().position(|&c| c == b'/') {
        let rpos = raw.iter().rposition(|&c| c == b'/').unwrap_or(pos);
        (&raw[..pos], &raw[rpos + 1..])
    } else {
        (raw, raw)
    };
    let pick = if last == QUAL_DEFAULT { first } else { last };
    if pick.len() >= 4
        && !pick.contains(&b'/')
        && is_high_value_screen_word(ByteSliceRef(pick)) == Flag::Raised
    {
        QualScreenWord::Word(ByteSliceRef(pick))
    } else {
        QualScreenWord::Skip
    }
}

fn intern_ci_static_name(
    words: Vec<ByteBox>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    let spec = RegexScreenSpec::AsciiCaseInsensitiveStaticName(words.into_boxed_slice());
    let id = regexes.iter().position(|r| *r == spec).map_or_else(
        || {
            regexes.push(spec);
            ScreenId(regexes.len() - 1)
        },
        ScreenId,
    );
    if !regex_ids.contains(&id) {
        regex_ids.push(id);
    }
}

pub(super) fn screen_pushed_shape(
    shape: &CompiledShape,
    needles: &mut Vec<ByteBox>,
    groups: &mut Vec<Box<[ScreenId]>>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    for set in &shape.source_one_of {
        screen_words(WordSlice(set), needles, groups);
    }
    for ft in &shape.fact_tests {
        if ft.property == SyntaxProperty::BindingTarget {
            match (ft.operator, &ft.expected) {
                (Comparison::Equal, CompiledFactConst::Bytes(b))
                    if ok_target(ByteSliceRef(b)) == Flag::Raised =>
                {
                    let words = [b.clone(), ESCAPE_PREFIX.into()];
                    push_screen_group(WordSlice(&words), needles, groups);
                }
                (Comparison::In, CompiledFactConst::ByteSet(bs))
                    if !bs.is_empty()
                        && bs.len() <= 6
                        && bs
                            .iter()
                            .all(|b| ok_target(ByteSliceRef(b)) == Flag::Raised) =>
                {
                    let mut words: Vec<Box<[u8]>> = bs.iter().cloned().collect();
                    words.push(ESCAPE_PREFIX.into());
                    push_screen_group(WordSlice(&words), needles, groups);
                }
                _ => {}
            }
        } else if ft.property == SyntaxProperty::QualifiedName {
            match (ft.operator, &ft.expected) {
                (Comparison::Equal, CompiledFactConst::Bytes(b)) => {
                    if let QualScreenWord::Word(seg) = qual_screen_word(ByteSliceRef(b)) {
                        let words: [Box<[u8]>; 3] = [
                            seg.0.into(),
                            BACKSLASH_BYTES.into(),
                            NON_ASCII_MARKER.into(),
                        ];
                        push_screen_group(WordSlice(&words), needles, groups);
                    }
                }
                (Comparison::In, CompiledFactConst::ByteSet(bs))
                    if !bs.is_empty() && bs.len() <= 32 =>
                {
                    let mut words: Vec<Box<[u8]>> = Vec::new();
                    let mut all_ok = true;
                    for b in bs {
                        let QualScreenWord::Word(seg) = qual_screen_word(ByteSliceRef(b)) else {
                            all_ok = false;
                            break;
                        };
                        if !words.iter().any(|w| w.as_ref() == seg.0) {
                            words.push(seg.0.into());
                        }
                    }
                    if all_ok && !words.is_empty() && words.len() <= 6 {
                        words.push(BACKSLASH_BYTES.into());
                        words.push(NON_ASCII_MARKER.into());
                        push_screen_group(WordSlice(&words), needles, groups);
                    }
                }
                _ => {}
            }
        } else if ft.property == SyntaxProperty::StaticName {
            match (ft.operator, &ft.expected) {
                (Comparison::Equal, CompiledFactConst::Bytes(b))
                    if b.len() >= 4
                        && is_high_value_screen_word(ByteSliceRef(b)) == Flag::Raised =>
                {
                    if b.iter().any(u8::is_ascii_alphabetic) {
                        intern_ci_static_name(
                            vec![ByteBox(b.clone()), ByteBox(BACKSLASH_BYTES.into())],
                            regexes,
                            regex_ids,
                        );
                    } else {
                        let words: [Box<[u8]>; 3] = [
                            b.clone(),
                            BACKSLASH_BYTES.into(),
                            NON_ASCII_MARKER.into(),
                        ];
                        push_screen_group(WordSlice(&words), needles, groups);
                    }
                }
                (Comparison::In, CompiledFactConst::ByteSet(bs))
                    if !bs.is_empty()
                        && bs.len() <= 6
                        && bs.iter().all(|b| {
                            b.len() >= 4
                                && is_high_value_screen_word(ByteSliceRef(b)) == Flag::Raised
                        }) =>
                {
                    if bs.iter().any(|b| b.iter().any(u8::is_ascii_alphabetic)) {
                        let mut words: Vec<ByteBox> =
                            bs.iter().map(|b| ByteBox(b.clone())).collect();
                        words.push(ByteBox(BACKSLASH_BYTES.into()));
                        intern_ci_static_name(words, regexes, regex_ids);
                    } else {
                        let mut words: Vec<Box<[u8]>> = bs.iter().cloned().collect();
                        words.push(BACKSLASH_BYTES.into());
                        words.push(NON_ASCII_MARKER.into());
                        push_screen_group(WordSlice(&words), needles, groups);
                    }
                }
                _ => {}
            }
        }
    }
    for e in &shape.edges {
        if classify::pos_seal(e.seal) == Flag::Raised {
            screen_pushed_shape(&e.target, needles, groups, regexes, regex_ids);
        }
    }
}

fn build_chunk(
    items: &[ChunkItem<'_>],
    word_count: Count,
) -> Result<LiteralChunk, DirectCompileError> {
    let mut sorted: Vec<ChunkItem<'_>> = items.to_vec();
    sorted.sort_by(|a, b| {
        b.bytes
            .0
            .len()
            .cmp(&a.bytes.0.len())
            .then_with(|| a.bytes.0.cmp(b.bytes.0))
    });
    let pats: Vec<&[u8]> = sorted.iter().map(|it| it.bytes.0).collect();
    let mut implies: Vec<Box<[u64]>> = Vec::with_capacity(pats.len());
    let mut rewind: Vec<usize> = Vec::with_capacity(pats.len());
    for item in &sorted {
        let pat = item.bytes.0;
        let self_id = item.id;
        let mut bits = vec![0_u64; word_count.0];
        bits[self_id.0 >> u32::from(WORD_SHIFT)] |= 1_u64 << (self_id.0 & usize::from(WORD_MASK));
        for other_item in &sorted {
            let other = other_item.bytes.0;
            let other_id = other_item.id;
            if other.len() <= pat.len()
                && !other.is_empty()
                && pat.windows(other.len()).any(|w| w == other)
            {
                bits[other_id.0 >> u32::from(WORD_SHIFT)] |=
                    1_u64 << (other_id.0 & usize::from(WORD_MASK));
            }
        }
        implies.push(bits.into_boxed_slice());
        let mut max_ov = 0_usize;
        for &other in &pats {
            let max_k = (pat.len().saturating_sub(1)).min(other.len().saturating_sub(1));
            for k in (max_ov + 1..=max_k).rev() {
                if pat[pat.len() - k..] == other[..k] {
                    max_ov = k;
                    break;
                }
            }
        }
        rewind.push(max_ov);
    }
    let mut all_bits = vec![0_u64; word_count.0];
    for bits in &implies {
        for (dst, &src) in all_bits.iter_mut().zip(bits.iter()) {
            *dst |= src;
        }
    }
    let ac = AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostFirst)
        .build(&pats)
        .map_err(|_| DirectCompileError::LiteralAutomaton)?;
    Ok(LiteralChunk {
        ac,
        implies: implies.into_boxed_slice(),
        all_bits: all_bits.into_boxed_slice(),
        rewind: rewind.into_boxed_slice(),
    })
}

pub(super) fn compact_literal_screen(
    raw_needles: &[ByteBox],
    clauses: &mut [CompiledClause],
    has_unscreened_file: Flag,
) -> Result<LiteralScreen, DirectCompileError> {
    if raw_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let is_escape = |w: ByteSliceRef<'_>| {
        w.0 == BACKSLASH_BYTES || w.0 == ESCAPE_PREFIX || w.0.is_empty()
    };
    let group_score = |g: &[ScreenId]| -> GroupScore {
        let min_len = g
            .iter()
            .filter(|id| !is_escape(ByteSliceRef(raw_needles[id.0].0.as_ref())))
            .map(|id| raw_needles[id.0].0.len())
            .min()
            .unwrap_or(0);
        let no_escape = usize::from(
            !g.iter()
                .any(|id| is_escape(ByteSliceRef(raw_needles[id.0].0.as_ref()))),
        );
        let min_rarity = g
            .iter()
            .filter(|id| !is_escape(ByteSliceRef(raw_needles[id.0].0.as_ref())))
            .map(|id| {
                raw_needles[id.0]
                    .0
                    .iter()
                    .copied()
                    .map(|b| classify::byte_rarity(CompilerByte(b)))
                    .max()
                    .unwrap_or(RarityScore(0))
            })
            .min()
            .unwrap_or(RarityScore(0));
        GroupScore {
            min_len: Count(min_len.min(16)),
            bonus: Count(no_escape + usize::from(g.len() == 1)),
            min_rarity,
            inv_count: Count(usize::MAX - g.len()),
        }
    };
    let mut kept_needles: Vec<Box<[u8]>> = Vec::new();
    let mut remap: Vec<ScreenRemap> = vec![ScreenRemap::Unmapped; raw_needles.len()];
    let mut intern_group = |group: &[ScreenId]| -> Box<[ScreenId]> {
        group
            .iter()
            .map(|old_id| match remap[old_id.0] {
                ScreenRemap::Mapped(new_id) => new_id,
                ScreenRemap::Unmapped => {
                    let nid = ScreenId(kept_needles.len());
                    kept_needles.push(raw_needles[old_id.0].0.clone());
                    remap[old_id.0] = ScreenRemap::Mapped(nid);
                    nid
                }
            })
            .collect()
    };
    for clause in clauses.iter_mut() {
        if clause.literal_groups.is_empty() {
            continue;
        }
        let mut ranked: Vec<Box<[ScreenId]>> = clause
            .literal_groups
            .iter()
            .filter(|g| {
                has_unscreened_file == Flag::Lowered
                    || g.iter().all(|id| {
                        let w = raw_needles[id.0].0.as_ref();
                        w.is_empty()
                            || w == BACKSLASH_BYTES
                            || is_high_value_screen_word(ByteSliceRef(w)) == Flag::Raised
                    })
            })
            .cloned()
            .collect();
        ranked.sort_by(|a, b| group_score(b).cmp(&group_score(a)));
        ranked.truncate(MAX_LITERAL_GROUPS);
        clause.literal_groups = ranked
            .iter()
            .map(|g| intern_group(g))
            .collect::<Vec<_>>()
            .into_boxed_slice();
    }
    if kept_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let word_count = Count(kept_needles.len().div_ceil(CHUNK_SIZE));
    let mut single_bytes = Vec::new();
    let mut finders = Vec::new();
    let mut finder_slot = vec![u16::MAX; kept_needles.len()];
    let mut non_ascii = NonAsciiScreen::Absent;
    let mut teddy = Vec::new();
    for (idx, pat) in kept_needles.iter().enumerate() {
        if pat.is_empty() {
            non_ascii = NonAsciiScreen::At(ScreenId(idx));
            continue;
        }
        if pat.len() == 1 {
            single_bytes.push((pat[0], ScreenId(idx)));
        } else if pat.len() <= 3 {
            if let Ok(slot) = u16::try_from(finders.len()) {
                finder_slot[idx] = slot;
                finders.push((Finder::new(pat).into_owned(), ScreenId(idx)));
            } else {
                teddy.push(ChunkItem {
                    bytes: ByteSliceRef(pat.as_ref()),
                    id: ScreenId(idx),
                });
            }
        } else {
            teddy.push(ChunkItem {
                bytes: ByteSliceRef(pat.as_ref()),
                id: ScreenId(idx),
            });
        }
    }
    let mut chunks = Vec::new();
    for part in teddy.chunks(CHUNK_SIZE) {
        chunks.push(build_chunk(part, word_count)?);
    }
    Ok(LiteralScreen::Automaton {
        chunks: chunks.into_boxed_slice(),
        single_bytes: single_bytes.into_boxed_slice(),
        finders: finders.into_boxed_slice(),
        finder_slot: finder_slot.into_boxed_slice(),
        non_ascii,
        pattern_count: Count(kept_needles.len()),
    })
}
