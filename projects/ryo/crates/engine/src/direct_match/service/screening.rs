//! Per-worker screening scratch, Aho-Corasick/regex pre-parse gate, and bitmask active flags.

use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::schema::{
    ClauseId, DescendBits, DirectProgram, LiteralScreen, RegexScreen, RegexScreenEntry,
    RequiredNeedle, RuleOrdinal,
};
use aho_corasick::Input;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSelection};
use ryo_language::{Count, Flag, NameText};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Pending,
    Matched,
    Missed,
}

pub(super) const KF_DESCEND: u8 = 1;
pub(super) const KF_ACTIVE: u8 = 2;
pub(super) const KF_CACHE_TOKS: u8 = 4;

pub(super) struct WorkerScratch {
    pub(super) admitted: Vec<Flag>,
    pub(super) admitted_bits: Vec<u64>,
    pub(super) prev_admitted_bits: Vec<u64>,
    pub(super) present_bits: Vec<u64>,
    regex_cache: Vec<Verdict>,
    pub(super) file_descend: DescendBits,
    pub(super) descend_unknown: Flag,
    pub(super) has_token_roots: Flag,
    pub(super) needs_tokens: Flag,
    pub(super) needs_cfg: Flag,
    pub(super) file_needs_ancestors: Flag,
    pub(super) any_kind_active: Flag,
    pub(super) active_token_roots: Vec<ClauseId>,
    pub(super) kind_flags: Vec<u8>,
    pub(super) line_starts: Vec<Count>,
    pub(super) scratch_tokens: Vec<SyntaxToken>,
    pub(super) dispatched_gen: Vec<u32>,
    pub(super) node_gen: u32,
    rule_has_emit: Vec<Flag>,
}

impl Default for WorkerScratch {
    fn default() -> Self {
        Self {
            admitted: Vec::new(),
            admitted_bits: Vec::new(),
            prev_admitted_bits: Vec::new(),
            present_bits: Vec::new(),
            regex_cache: Vec::new(),
            file_descend: DescendBits::default(),
            descend_unknown: Flag::Lowered,
            has_token_roots: Flag::Lowered,
            needs_tokens: Flag::Lowered,
            needs_cfg: Flag::Lowered,
            file_needs_ancestors: Flag::Lowered,
            any_kind_active: Flag::Lowered,
            active_token_roots: Vec::new(),
            kind_flags: Vec::new(),
            line_starts: Vec::new(),
            scratch_tokens: Vec::new(),
            dispatched_gen: Vec::new(),
            node_gen: 0,
            rule_has_emit: Vec::new(),
        }
    }
}

pub(super) struct TokenRootPlan {
    pub(super) check_tokens: Flag,
    pub(super) selection: TokenSelection,
}

#[inline]
pub(super) fn bump_idx(v: &mut Vec<Count>, idx: Count, delta: Count) {
    if v.len() <= idx.0 {
        v.resize(idx.0 + 1, Count(0));
    }
    if let Some(slot) = v.get_mut(idx.0) {
        slot.0 += delta.0;
    }
}

#[inline]
pub(super) fn bump_rule(v: &mut Vec<Count>, rule: RuleOrdinal, delta: Count) {
    bump_idx(v, Count(rule.0), delta);
}

pub(super) fn needles_ok(needles: &[RequiredNeedle], hay: &[u8]) -> Flag {
    for RequiredNeedle::AnyOf(ps) in needles {
        if !ps.iter().any(|p| p.is_in(hay)) {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

fn has_non_ascii_bytes(src: &[u8]) -> bool {
    let chunks = src.chunks_exact(8);
    let rem = chunks.remainder();
    for chunk in chunks {
        let word = u64::from_ne_bytes([
            chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
        ]);
        if (word & 0x8080_8080_8080_8080) != 0 {
            return true;
        }
    }
    rem.iter().any(|&b| b >= 0x80)
}

#[inline]
const fn swar_has_byte(word: u64, byte: u8) -> bool {
    let x = word ^ u64::from_ne_bytes([byte; 8]);
    (x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080) != 0
}

fn char_class_matches_single_pass(
    src: &[u8],
    control_bytes: &[u8],
    lead_mask: &[u64; 2],
    ranges: &[(char, char)],
) -> bool {
    let (c0, c1, use_swar_ctrl) = match control_bytes {
        [] => (0_u8, 0_u8, false),
        [a] => (*a, *a, true),
        [a, b] => (*a, *b, true),
        _ => {
            if control_bytes
                .iter()
                .any(|&b| memchr::memchr(b, src).is_some())
            {
                return true;
            }
            (0_u8, 0_u8, false)
        }
    };
    let check_uni = !ranges.is_empty();
    let mut i = 0_usize;
    let len = src.len();
    while i + 8 <= len {
        let word = u64::from_ne_bytes([
            src[i],
            src[i + 1],
            src[i + 2],
            src[i + 3],
            src[i + 4],
            src[i + 5],
            src[i + 6],
            src[i + 7],
        ]);
        if use_swar_ctrl && (swar_has_byte(word, c0) || (c1 != c0 && swar_has_byte(word, c1))) {
            return true;
        }
        if check_uni && (word & 0x8080_8080_8080_8080) != 0 {
            for k in 0..8 {
                let b = src[i + k];
                if b >= 0x80 {
                    let idx = b - 0x80;
                    if (lead_mask[usize::from(idx >> 6)] & (1_u64 << (idx & 63))) != 0
                        && let Ok(s) = std::str::from_utf8(&src[i + k..len.min(i + k + 4)])
                        && let Some(ch) = s.chars().next()
                        && ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi)
                    {
                        return true;
                    }
                }
            }
        }
        i += 8;
    }
    while i < len {
        let b = src[i];
        if use_swar_ctrl && (b == c0 || b == c1) {
            return true;
        }
        if check_uni && b >= 0x80 {
            let idx = b - 0x80;
            if (lead_mask[usize::from(idx >> 6)] & (1_u64 << (idx & 63))) != 0
                && let Ok(s) = std::str::from_utf8(&src[i..len.min(i + 4)])
                && let Some(ch) = s.chars().next()
                && ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi)
            {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn regex_screen_matches(entry: &RegexScreenEntry, src: &[u8]) -> bool {
    match entry {
        RegexScreenEntry::General(re) => re.is_match(src),
        RegexScreenEntry::CharClass {
            control_bytes,
            unicode_lead_mask,
            unicode_ranges,
        } => char_class_matches_single_pass(src, control_bytes, unicode_lead_mask, unicode_ranges),
        RegexScreenEntry::NonPrintable {
            control_bytes,
            needs_non_ascii,
            regex,
        } => {
            let may_hit = (*needs_non_ascii == Flag::Raised && has_non_ascii_bytes(src))
                || match control_bytes.as_ref() {
                    [] => false,
                    [a] => memchr::memchr(*a, src).is_some(),
                    [a, b] => memchr::memchr2(*a, *b, src).is_some(),
                    [a, b, c] => memchr::memchr3(*a, *b, *c, src).is_some(),
                    bs => bs.iter().any(|&b| memchr::memchr(b, src).is_some()),
                };
            may_hit && regex.is_match(src)
        }
    }
}

pub(super) fn token_root_may_match(
    program: &DirectProgram,
    active: &[ClauseId],
    nbytes: &[u8],
) -> Flag {
    for &cid in active {
        let c = &program.clauses[cid.0];
        let g = program.fast_gates[cid.0];
        if nbytes.len() < usize::from(g.min_len) {
            continue;
        }
        if g.needle_a != 0 {
            let found = if g.needle_b != 0 {
                memchr::memchr2(g.needle_a, g.needle_b, nbytes).is_some()
            } else {
                memchr::memchr(g.needle_a, nbytes).is_some()
            };
            if !found {
                continue;
            }
        }
        if !c.root_needles.is_empty() {
            if needles_ok(&c.root_needles, nbytes) == Flag::Raised {
                return Flag::Raised;
            }
            continue;
        }
        if let Some(tr) = &c.token_root
            && let Some(re) = &tr.unanchored_regex
        {
            if re.is_match(nbytes) {
                return Flag::Raised;
            }
            continue;
        }
        return Flag::Raised;
    }
    Flag::Lowered
}

pub(super) fn screen_file<E: EvaluatorServicePort>(
    program: &DirectProgram,
    eval: &E,
    file: NameText<'_>,
    src: &[u8],
    s: &mut WorkerScratch,
) -> Flag {
    s.admitted.clear();
    let mut any_p = false;
    for c in &program.clauses {
        let ok = if c.file_guards.is_empty() && c.file_or_groups.is_empty() {
            Flag::Raised
        } else {
            eval.file_guards_hold(&c.file_guards, &c.file_or_groups, file)
        };
        any_p |= ok == Flag::Raised;
        s.admitted.push(ok);
    }
    if !any_p {
        return Flag::Lowered;
    }
    if let LiteralScreen::Automaton {
        chunks,
        single_bytes,
        pattern_count,
    } = &program.literal_screen
    {
        s.present_bits.clear();
        s.present_bits.resize(pattern_count.0.div_ceil(64), 0_u64);
        for &(byte, id) in single_bytes {
            if memchr::memchr(byte, src).is_some()
                && let Some(w) = s.present_bits.get_mut(id.0 >> 6_u32)
            {
                *w |= 1_u64 << (id.0 & 63);
            }
        }
        for chunk in chunks {
            let mut pos = 0_usize;
            while pos < src.len() {
                let Some(m) = chunk.ac.find(Input::new(src).span(pos..src.len())) else {
                    break;
                };
                let pat = m.pattern().as_usize();
                let mut all_done = true;
                for ((dst, &bits), &need) in s
                    .present_bits
                    .iter_mut()
                    .zip(chunk.implies[pat].iter())
                    .zip(chunk.all_bits.iter())
                {
                    *dst |= bits;
                    all_done &= (*dst & need) == need;
                }
                if all_done {
                    break;
                }
                pos = m.end() - chunk.rewind[pat];
            }
        }
    }
    let mut need_re = false;
    for (c, sl) in program.clauses.iter().zip(&mut s.admitted) {
        if *sl == Flag::Lowered {
            continue;
        }
        if c.literal_groups.iter().all(|g| {
            g.iter().any(|id| {
                s.present_bits
                    .get(id.0 >> 6_u32)
                    .is_some_and(|w| (w & (1_u64 << (id.0 & 63))) != 0)
            })
        }) {
            need_re |= !c.regex_ids.is_empty();
        } else {
            *sl = Flag::Lowered;
        }
    }
    if need_re && let RegexScreen::Patterns(ps) = &program.regex_screen {
        s.regex_cache.clear();
        s.regex_cache.resize(ps.len(), Verdict::Pending);
        for (c, sl) in program.clauses.iter().zip(&mut s.admitted) {
            if *sl == Flag::Lowered || c.regex_ids.is_empty() {
                continue;
            }
            if !c.regex_ids.iter().all(|id| {
                let cur = s.regex_cache.get(id.0).copied().unwrap_or(Verdict::Pending);
                if cur != Verdict::Pending {
                    return cur == Verdict::Matched;
                }
                let m = ps.get(id.0).is_some_and(|re| regex_screen_matches(re, src));
                if let Some(cell) = s.regex_cache.get_mut(id.0) {
                    *cell = if m { Verdict::Matched } else { Verdict::Missed };
                }
                m
            }) {
                *sl = Flag::Lowered;
            }
        }
    }
    // Prune `exclude` clauses for any rule whose `emit` clauses were all screened out.
    s.rule_has_emit.clear();
    s.rule_has_emit
        .resize(program.profile.rules.0, Flag::Lowered);
    for (c, &ok) in program.clauses.iter().zip(&s.admitted) {
        if ok == Flag::Raised
            && !matches!(
                c.extent,
                ryo_plan::pattern_plan::types::MatchExtent::Exclude(_)
                    | ryo_plan::pattern_plan::types::MatchExtent::ExcludeSpan(_)
            )
            && let Some(slot) = s.rule_has_emit.get_mut(c.rule.0)
        {
            *slot = Flag::Raised;
        }
    }
    for (c, ok) in program.clauses.iter().zip(&mut s.admitted) {
        if *ok == Flag::Raised
            && matches!(
                c.extent,
                ryo_plan::pattern_plan::types::MatchExtent::Exclude(_)
                    | ryo_plan::pattern_plan::types::MatchExtent::ExcludeSpan(_)
            )
            && s.rule_has_emit.get(c.rule.0) != Some(&Flag::Raised)
        {
            *ok = Flag::Lowered;
        }
    }
    s.admitted_bits.clear();
    s.admitted_bits.resize(program.clauses.len().div_ceil(64), 0_u64);
    s.file_descend = DescendBits::default();
    s.descend_unknown = Flag::Lowered;
    s.has_token_roots = Flag::Lowered;
    s.needs_tokens = Flag::Lowered;
    s.needs_cfg = Flag::Lowered;
    s.file_needs_ancestors = Flag::Lowered;
    let mut any = Flag::Lowered;
    for (idx, (c, &ok)) in program.clauses.iter().zip(&s.admitted).enumerate() {
        if ok != Flag::Raised {
            continue;
        }
        any = Flag::Raised;
        if let Some(w) = s.admitted_bits.get_mut(idx >> 6_u32) {
            *w |= 1_u64 << (idx & 63);
        }
        for (d, src_w) in s.file_descend.0.iter_mut().zip(&c.descend_bits.0) {
            *d |= *src_w;
        }
        if c.descend_unknown == Flag::Raised {
            s.descend_unknown = Flag::Raised;
        }
        if c.token_root.is_some() {
            s.has_token_roots = Flag::Raised;
        }
        if c.needs_tokens == Flag::Raised {
            s.needs_tokens = Flag::Raised;
        }
        if c.needs_cfg == Flag::Raised {
            s.needs_cfg = Flag::Raised;
        }
        if c.needs_ancestors == Flag::Raised {
            s.file_needs_ancestors = Flag::Raised;
        }
    }
    any
}

pub(super) fn prepare_active_tables<T: SyntaxTreeServicePort>(
    program: &DirectProgram,
    tree: &T,
    d: &mut WorkerScratch,
) -> TokenRootPlan {
    let (mut ct, mut tm, mut tw) = (Flag::Lowered, KindMask::empty(), false);
    d.active_token_roots.clear();
    if d.has_token_roots == Flag::Raised {
        for (idx, (c, &ok)) in program.clauses.iter().zip(&d.admitted).enumerate() {
            let Some(tr) = &c.token_root else {
                continue;
            };
            if ok != Flag::Raised {
                continue;
            }
            let mut active = false;
            if tr.kinds.is_empty() {
                ct = Flag::Raised;
                tw = true;
                active = true;
            } else {
                for &k in &tr.kinds {
                    if tree.has_token_kind(k) == Flag::Raised {
                        ct = Flag::Raised;
                        tm.insert(k);
                        tw |= tr.whole_tokens == Flag::Raised;
                        active = true;
                    }
                }
            }
            if active {
                d.active_token_roots.push(ClauseId(idx));
            }
        }
    }
    let selection = if tw {
        TokenSelection::All
    } else {
        TokenSelection::Only(tm)
    };
    d.line_starts.clear();
    if !d.kind_flags.is_empty() && d.admitted_bits == d.prev_admitted_bits {
        return TokenRootPlan {
            check_tokens: ct,
            selection,
        };
    }
    d.prev_admitted_bits.clear();
    d.prev_admitted_bits.extend_from_slice(&d.admitted_bits);
    if d.dispatched_gen.len() < program.clauses.len() {
        d.dispatched_gen.resize(program.clauses.len(), 0);
    }
    let any_active = program.any_kind_set.intersects(&d.admitted_bits);
    d.any_kind_active = if any_active {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let any_tok_count = program.any_kind_tok_set.count_live(&d.admitted_bits);
    let any_reuse = program.any_kind_reuse_tok_set.intersects(&d.admitted_bits);
    d.kind_flags.clear();
    d.kind_flags.reserve(program.kind_clause_sets.len());
    for (kidx, cset) in program.kind_clause_sets.iter().enumerate() {
        let any_in_kind = cset.intersects(&d.admitted_bits);
        let desc_bit = if kidx < 1024 {
            (d.file_descend.0[kidx >> 6_u32] & (1_u64 << (kidx & 63))) != 0
        } else {
            d.descend_unknown == Flag::Raised
        };
        let mut kf = 0_u8;
        if desc_bit {
            kf |= KF_DESCEND;
        }
        if any_in_kind || any_active {
            kf |= KF_ACTIVE;
            let toks = any_tok_count + program.kind_token_sets[kidx].count_live(&d.admitted_bits);
            if toks >= 2
                || any_reuse
                || program.kind_reuse_tok_sets[kidx].intersects(&d.admitted_bits)
            {
                kf |= KF_CACHE_TOKS;
            }
        }
        d.kind_flags.push(kf);
    }
    TokenRootPlan {
        check_tokens: ct,
        selection,
    }
}
