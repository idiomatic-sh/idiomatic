//! Pre-parse literal/directory screening, needle deduplication, and comment policy compilation.

use super::ShapeCtx;
use super::regex_opt::extract_hir_needles;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CompiledClause, CompiledPolicy, DirectoryGate, LiteralChunk, LiteralScreen, RequiredNeedle,
    ScreenId,
};
use aho_corasick::{AhoCorasick, MatchKind};
use regex::bytes::Regex;
use regex_syntax::Parser as HirParser;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Hir, HirKind, Look};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{Comparison, EmissionPolicy, MatchProperty, MatchValue};
use ryo_table::table::types::Count;

pub(super) use super::regex_opt::{
    compile_capture_pattern, compile_compiled_regex, compile_regex_screen_entry,
    is_unanchored_regex,
};

pub(super) fn screen_words(
    words: &[Box<[u8]>],
    needles: &mut Vec<Box<[u8]>>,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    let ok_word = |b: &[u8]| {
        b.len() >= 4
            && b.iter()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'<' | b'/'))
    };
    if words.is_empty() || words.len() > 8 || !words.iter().all(|b| ok_word(b.as_ref())) {
        return;
    }
    let g: Box<[ScreenId]> = words
        .iter()
        .map(|b| {
            needles
                .iter()
                .position(|x| x.as_ref() == b.as_ref())
                .map_or_else(
                    || {
                        needles.push(b.clone());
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

pub(super) const fn byte_rarity(b: u8) -> u8 {
    match b {
        0 => 0,
        b' ' | b'\t' | b'\n' | b'\r' => 1,
        b'e' | b't' | b'a' | b'o' | b'i' | b'n' | b's' | b'r' => 2,
        b'l' | b'c' | b'd' | b'u' | b'm' | b'p' | b'f' | b'g' => 3,
        b'a'..=b'z' => 4,
        b'0'..=b'9' => 5,
        b'\'' | b'"' | b'.' | b',' | b'(' | b')' | b'{' | b'}' | b';' => 6,
        b'A'..=b'Z' => 8,
        b'\\' | b'$' | b'?' | b'!' | b'~' | b'^' | b'%' | b'#' | b'@' | b'`' => 10,
        _ => 9,
    }
}

fn needle_score(n: &RequiredNeedle) -> (usize, usize, u8, usize) {
    let rarity = |bytes: &[u8]| bytes.iter().copied().map(byte_rarity).max().unwrap_or(0);
    let RequiredNeedle::AnyOf(g) = n;
    (
        if g.len() == 1 { 2 } else { 1 },
        g.iter().map(|i| i.as_bytes().len()).min().unwrap_or(0),
        g.iter()
            .map(|i| rarity(i.as_bytes()))
            .min()
            .unwrap_or(0),
        usize::MAX - g.len(),
    )
}

fn needle_subsumed_by(sub: &RequiredNeedle, sup: &RequiredNeedle) -> bool {
    let (RequiredNeedle::AnyOf(subs), RequiredNeedle::AnyOf(sups)) = (sub, sup);
    sups.iter().all(|b| {
        let bb = b.as_bytes();
        subs.iter().any(|a| {
            let ab = a.as_bytes();
            !ab.is_empty() && ab.len() <= bb.len() && bb.windows(ab.len()).any(|w| w == ab)
        })
    })
}

pub(super) fn add_needle(list: &mut Vec<RequiredNeedle>, cand: RequiredNeedle) {
    let RequiredNeedle::AnyOf(ref g) = cand;
    if g.is_empty() {
        return;
    }
    if list.iter().any(|existing| needle_subsumed_by(&cand, existing)) {
        return;
    }
    list.retain(|existing| !needle_subsumed_by(existing, &cand));
    list.push(cand);
    list.sort_by(|a, b| needle_score(b).cmp(&needle_score(a)));
    if list.len() > 3 {
        list.truncate(3);
    }
}

fn build_chunk(
    items: &[(&[u8], ScreenId)],
    word_count: usize,
) -> Result<LiteralChunk, DirectCompileError> {
    let mut sorted: Vec<(&[u8], ScreenId)> = items.to_vec();
    sorted.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(b.0)));
    let pats: Vec<&[u8]> = sorted.iter().map(|(p, _)| *p).collect();
    let mut implies: Vec<Box<[u64]>> = Vec::with_capacity(pats.len());
    let mut rewind: Vec<usize> = Vec::with_capacity(pats.len());
    for &(pat, self_id) in &sorted {
        let mut bits = vec![0_u64; word_count];
        bits[self_id.0 >> 6_u32] |= 1_u64 << (self_id.0 & 63);
        for &(other, other_id) in &sorted {
            if other.len() <= pat.len()
                && !other.is_empty()
                && pat.windows(other.len()).any(|w| w == other)
            {
                bits[other_id.0 >> 6_u32] |= 1_u64 << (other_id.0 & 63);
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
    let mut all_bits = vec![0_u64; word_count];
    for bits in &implies {
        for (dst, &src) in all_bits.iter_mut().zip(bits.iter()) {
            *dst |= src;
        }
    }
    let ac = AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostFirst)
        .build(&pats)
        .map_err(|_e| DirectCompileError::LiteralAutomaton)?;
    Ok(LiteralChunk {
        ac,
        implies: implies.into_boxed_slice(),
        all_bits: all_bits.into_boxed_slice(),
        rewind: rewind.into_boxed_slice(),
    })
}

pub(super) fn compact_literal_screen(
    raw_needles: &[Box<[u8]>],
    clauses: &mut [CompiledClause],
) -> Result<LiteralScreen, DirectCompileError> {
    if raw_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let group_score = |g: &[ScreenId]| -> (usize, usize, u8, usize) {
        let min_len = g
            .iter()
            .map(|id| raw_needles[id.0].len())
            .min()
            .unwrap_or(0);
        let single_bonus = usize::from(g.len() == 1);
        let min_rarity = g
            .iter()
            .map(|id| {
                raw_needles[id.0]
                    .iter()
                    .copied()
                    .map(byte_rarity)
                    .max()
                    .unwrap_or(0)
            })
            .min()
            .unwrap_or(0);
        (
            min_len.min(16),
            single_bonus,
            min_rarity,
            usize::MAX - g.len(),
        )
    };
    let mut kept_needles: Vec<Box<[u8]>> = Vec::new();
    let mut remap: Vec<Option<ScreenId>> = vec![None; raw_needles.len()];
    for clause in clauses.iter_mut() {
        if clause.literal_groups.is_empty() {
            continue;
        }
        if let Some(best_group) = clause
            .literal_groups
            .iter()
            .max_by_key(|g| group_score(g.as_ref()))
            .cloned()
        {
            let new_group: Box<[ScreenId]> = best_group
                .iter()
                .map(|old_id| {
                    if let Some(new_id) = remap[old_id.0] {
                        new_id
                    } else {
                        let nid = ScreenId(kept_needles.len());
                        kept_needles.push(raw_needles[old_id.0].clone());
                        remap[old_id.0] = Some(nid);
                        nid
                    }
                })
                .collect();
            clause.literal_groups = Box::new([new_group]);
        }
    }
    if kept_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let word_count = kept_needles.len().div_ceil(64);
    let (mut single_bytes, mut len2, mut len3, mut len4plus) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (idx, pat) in kept_needles.iter().enumerate() {
        match pat.len() {
            0 => {}
            1 => single_bytes.push((pat[0], ScreenId(idx))),
            2 => len2.push((pat.as_ref(), ScreenId(idx))),
            3 => len3.push((pat.as_ref(), ScreenId(idx))),
            _ => len4plus.push((pat.as_ref(), ScreenId(idx))),
        }
    }
    let mut chunks = Vec::new();
    for (group, cap) in [(len2, 16), (len3, 32), (len4plus, 48)] {
        for part in group.chunks(cap) {
            chunks.push(build_chunk(part, word_count)?);
        }
    }
    Ok(LiteralScreen::Automaton {
        chunks: chunks.into_boxed_slice(),
        single_bytes: single_bytes.into_boxed_slice(),
        pattern_count: Count(kept_needles.len()),
    })
}

pub(super) fn screen_pos_regex(
    pat: &str,
    needles_out: Option<&mut Vec<RequiredNeedle>>,
    needles: &mut Vec<Box<[u8]>>,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    let Ok(hir) = regex_syntax::parse(pat) else {
        return;
    };
    if let Some(target_needles) = needles_out {
        extract_hir_needles(&hir, target_needles);
    }
    intern_hir(&hir, needles, groups);
}

pub(super) fn compile_pos_regex(
    pat: &str,
    needles_out: &mut Vec<RequiredNeedle>,
    ctx: &mut ShapeCtx<'_>,
    pos: Flag,
    scr_re: Flag,
) -> Result<Regex, DirectCompileError> {
    let re = Regex::new(pat).map_err(|_e| DirectCompileError::InvalidRegex)?;
    if let Ok(hir) = regex_syntax::parse(pat) {
        extract_hir_needles(&hir, needles_out);
        if pos == Flag::Raised {
            let before = ctx.literal_groups.len();
            intern_hir(&hir, &mut ctx.pack.needles, &mut ctx.literal_groups);
            if scr_re == Flag::Raised
                && ctx.literal_groups.len() == before
                && let Ok(un) = strip_anchors(hir)
                && un.properties().minimum_len().is_some_and(|n| n > 0)
            {
                let txt = un.to_string().into_boxed_str();
                let id = ctx.pack.regexes.iter().position(|r| *r == txt).map_or_else(
                    || {
                        ctx.pack.regexes.push(txt);
                        ScreenId(ctx.pack.regexes.len() - 1)
                    },
                    ScreenId,
                );
                if !ctx.regex_ids.contains(&id) {
                    ctx.regex_ids.push(id);
                }
            }
        }
    }
    Ok(re)
}

fn strip_anchors(hir: Hir) -> Result<Hir, DirectCompileError> {
    match hir.into_kind() {
        HirKind::Empty => Ok(Hir::empty()),
        HirKind::Literal(l) => Ok(Hir::literal(l.0)),
        HirKind::Class(c) => Ok(Hir::class(c)),
        HirKind::Look(
            Look::Start | Look::End | Look::StartLF | Look::EndLF | Look::StartCRLF | Look::EndCRLF,
        ) => Ok(Hir::empty()),
        HirKind::Look(_) => Err(DirectCompileError::InvalidRegex),
        HirKind::Repetition(mut r) => {
            r.sub = Box::new(strip_anchors(*r.sub)?);
            Ok(Hir::repetition(r))
        }
        HirKind::Capture(mut c) => {
            c.sub = Box::new(strip_anchors(*c.sub)?);
            Ok(Hir::capture(c))
        }
        HirKind::Concat(s) => Ok(Hir::concat(
            s.into_iter()
                .map(strip_anchors)
                .collect::<Result<Vec<_>, _>>()?,
        )),
        HirKind::Alternation(s) => Ok(Hir::alternation(
            s.into_iter()
                .map(strip_anchors)
                .collect::<Result<Vec<_>, _>>()?,
        )),
    }
}

fn intern_hir(hir: &Hir, needles: &mut Vec<Box<[u8]>>, groups: &mut Vec<Box<[ScreenId]>>) {
    if let Some(lits) = Extractor::new().extract(hir).literals()
        && !lits.is_empty()
        && lits.len() <= 8
    {
        let ws: Vec<Box<[u8]>> = lits.iter().map(|l| l.as_bytes().into()).collect();
        let before = groups.len();
        screen_words(&ws, needles, groups);
        if groups.len() > before {
            return;
        }
    }
    match hir.kind() {
        HirKind::Capture(c) => intern_hir(&c.sub, needles, groups),
        HirKind::Repetition(r) if r.min >= 1 => intern_hir(&r.sub, needles, groups),
        HirKind::Concat(ps) => ps.iter().for_each(|p| intern_hir(p, needles, groups)),
        _ => {}
    }
}

pub(super) fn compile_policy(
    sup: &EmissionPolicy,
    st: &mut super::PackState,
) -> Result<CompiledPolicy, DirectCompileError> {
    match sup {
        EmissionPolicy::Unconditional => Ok(CompiledPolicy::Unconditional),
        EmissionPolicy::Suppress(req) => Ok(CompiledPolicy::Suppress(req.clone())),
        EmissionPolicy::Comments {
            rule,
            directive,
            entry,
        } => {
            let spec = (directive.as_ref().into(), entry.as_ref().into());
            if let Some(prev) = &st.comment_spec {
                if *prev != spec {
                    return Err(DirectCompileError::ConflictingCommentGrammar);
                }
            } else {
                st.comment_spec = Some(spec);
            }
            Ok(CompiledPolicy::Comments(rule.as_ref().into()))
        }
    }
}

pub(super) fn compute_dir_gate(clauses: &[CompiledClause]) -> DirectoryGate {
    if clauses.is_empty() {
        return DirectoryGate::AllDirectories;
    }
    let mut ps: Vec<Box<str>> = Vec::new();
    for c in clauses {
        let p = c.file_guards.iter().find_map(|g| {
            let MatchValue::Read(_, MatchProperty::File) = &g.condition.left else {
                return None;
            };
            match (g.condition.comparison, &g.condition.right) {
                (Comparison::Equal, MatchValue::Bytes(w)) => w
                    .as_ref()
                    .rsplit_once('/')
                    .map(|(d, _)| format!("{d}/").into_boxed_str()),
                (Comparison::Matches, MatchValue::Bytes(pat)) => {
                    let Ok(parsed) = HirParser::new().parse(pat.as_ref()) else {
                        return None;
                    };
                    let HirKind::Concat(items) = parsed.into_kind() else {
                        return None;
                    };
                    if !matches!(
                        items.first().map(Hir::kind),
                        Some(HirKind::Look(Look::Start))
                    ) {
                        return None;
                    }
                    let mut lit = Vec::new();
                    for it in items.iter().skip(1) {
                        if let HirKind::Literal(b) = it.kind() {
                            lit.extend_from_slice(&b.0);
                        } else {
                            break;
                        }
                    }
                    let Ok(prefix) = std::str::from_utf8(&lit) else {
                        return None;
                    };
                    prefix
                        .rsplit_once('/')
                        .map(|(d, _)| format!("{d}/").into_boxed_str())
                }
                _ => None,
            }
        });
        let Some(p) = p else {
            return DirectoryGate::AllDirectories;
        };
        if !ps.contains(&p) {
            ps.push(p);
        }
    }
    DirectoryGate::Prefixes(ps.into_boxed_slice())
}
