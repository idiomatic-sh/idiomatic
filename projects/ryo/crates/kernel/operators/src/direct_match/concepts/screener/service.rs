//! Profiled `ScreenerServicePort` implementation.

use super::constants::{
    KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND, POINT_ADMIT, POINT_FILE_GUARDS, POINT_LITERAL,
    POINT_PREPARE, POINT_PREPARE_EXCLUDE, POINT_REGEX,
};
use super::interface::{ScreenerServicePort, ScreenerTableSessionServicePort};
use super::types::{ActiveScreenView, ExcludePlan, ScreenWorkerScratch, TokenRootPlan, Verdict};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::schema::{BitWord, ClauseId, DescendBits, DirectHit, DirectProgram, FileContext, FileScreenFlags, KindFlagBits, KindTokCount, LiteralScreen, NonAsciiScreen, RegexScreen, SourceBytes, TokenRootPresence};
use aho_corasick::Input;
use instrumentation::{Instruments, PointName};
use memchr::memmem::Finder;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::MatchExtent;

mod bytes;

enum ScreenPoint {
    FileGuards,
    Literal,
    Regex,
    Admit,
    Prepare,
    PrepareExclude,
}

impl From<ScreenPoint> for PointName {
    fn from(point: ScreenPoint) -> Self {
        match point {
            ScreenPoint::FileGuards => POINT_FILE_GUARDS.into(),
            ScreenPoint::Literal => POINT_LITERAL.into(),
            ScreenPoint::Regex => POINT_REGEX.into(),
            ScreenPoint::Admit => POINT_ADMIT.into(),
            ScreenPoint::Prepare => POINT_PREPARE.into(),
            ScreenPoint::PrepareExclude => POINT_PREPARE_EXCLUDE.into(),
        }
    }
}

pub(super) struct ScreenerService<E, I> {
    eval: E,
    instruments: I,
    scratch: ScreenWorkerScratch,
}

impl<E: EvaluatorServicePort, I: Instruments> ScreenerService<E, I> {
    pub(super) fn new(eval: E, instruments: I) -> Self {
        Self {
            eval,
            instruments,
            scratch: ScreenWorkerScratch {
                admitted: Vec::new(),
                admitted_bits: Vec::new(),
                present_bits: Vec::new(),
                finder_cache: Vec::new(),
                regex_cache: Vec::new(),
                file_descend: DescendBits::default(),
                descend_unknown: Flag::Lowered,
                has_token_roots: Flag::Lowered,
                needs_tokens: Flag::Lowered,
                needs_cfg: Flag::Lowered,
                file_needs_ancestors: Flag::Lowered,
                active_token_roots: Vec::new(),
                kind_flags: Vec::new(),
                kind_tok_scratch: Vec::new(),
                trie_live: Vec::new(),
                rule_has_emit: Vec::new(),
                hit_rules: Vec::new(),
            },
        }
    }

    #[inline]
    fn bit_is_set(&self, cid: ClauseId) -> Flag {
        if self
            .scratch
            .admitted_bits
            .get(cid.0 >> 6_u32)
            .is_some_and(|w| (w.0 & (1_u64 << (cid.0 & 63))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

impl<E: EvaluatorServicePort, I: Instruments> ScreenerServicePort for ScreenerService<E, I> {
    type TableSession<'a, T: SyntaxTreeServicePort + 'a>
        = ScreenerReader<'a, Self, T>
    where
        Self: 'a;

    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        let any_p = self.instruments.measure(ScreenPoint::FileGuards.into(), || {
            self.scratch.admitted.clear();
            self.scratch.admitted.resize(program.clauses.len(), Flag::Raised);
            for g in &program.file_guard_groups {
                let rep = &program.clauses[g.representative.0];
                if self
                    .eval
                    .file_guards_hold(&rep.file_guards, &rep.file_or_groups, file)
                    == Flag::Lowered
                {
                    for &cid in &g.members {
                        self.scratch.admitted[cid.0] = Flag::Lowered;
                    }
                }
            }
            program.base_admit.any_unscreened == Flag::Raised
                || self.scratch.admitted.iter().any(|&ok| ok == Flag::Raised)
        });
        if !any_p {
            self.scratch.admitted_bits.clear();
            self.scratch
                .admitted_bits
                .resize(program.base_admit.admitted_bits.len(), BitWord(0));
            self.scratch.file_descend = DescendBits::default();
            self.scratch.descend_unknown = Flag::Lowered;
            self.scratch.has_token_roots = Flag::Lowered;
            self.scratch.needs_tokens = Flag::Lowered;
            self.scratch.needs_cfg = Flag::Lowered;
            self.scratch.file_needs_ancestors = Flag::Lowered;
            return Flag::Lowered;
        }
        let need_re = self.instruments.measure(ScreenPoint::Literal.into(), || {
            let mut finders_slice: &[(Finder<'static>, _)] = &[];
            let mut finder_slot_slice: &[u16] = &[];
            if let LiteralScreen::Automaton {
                chunks,
                single_bytes,
                finders,
                finder_slot,
                non_ascii,
                pattern_count,
            } = &program.literal_screen
            {
                self.scratch.present_bits.clear();
                self.scratch
                    .present_bits
                    .resize(pattern_count.0.div_ceil(64), BitWord(0));
                self.scratch.finder_cache.clear();
                self.scratch
                    .finder_cache
                    .resize(finders.len(), Verdict::Pending);
                finders_slice = finders;
                finder_slot_slice = finder_slot;
                if let NonAsciiScreen::At(id) = *non_ascii
                    && bytes::has_non_ascii_bytes(src) == Flag::Raised
                    && let Some(w) = self.scratch.present_bits.get_mut(id.0 >> 6_u32)
                {
                    w.0 |= 1_u64 << (id.0 & 63);
                }
                for &(byte, id) in single_bytes {
                    if memchr::memchr(byte, src.0).is_some()
                        && let Some(w) = self.scratch.present_bits.get_mut(id.0 >> 6_u32)
                    {
                        w.0 |= 1_u64 << (id.0 & 63);
                    }
                }
                for chunk in chunks {
                    let mut pos = 0_usize;
                    while pos < src.0.len() {
                        let Some(m) = chunk.ac.find(Input::new(src.0).span(pos..src.0.len())) else {
                            break;
                        };
                        let pat = m.pattern().as_usize();
                        let mut all_done = true;
                        for ((dst, &bits), &need) in self
                            .scratch
                            .present_bits
                            .iter_mut()
                            .zip(chunk.implies[pat].iter())
                            .zip(chunk.all_bits.iter())
                        {
                            dst.0 |= bits;
                            all_done &= (dst.0 & need) == need;
                        }
                        if all_done {
                            break;
                        }
                        pos = m.end() - chunk.rewind[pat];
                    }
                }
            }
            let mut need_re = false;
            for &cid in &program.screened_clauses {
                if self.scratch.admitted[cid.0] == Flag::Lowered {
                    continue;
                }
                let c = &program.clauses[cid.0];
                let lit_ok = c.literal_groups.iter().all(|g| {
                    if g.iter().any(|id| {
                        self.scratch
                            .present_bits
                            .get(id.0 >> 6_u32)
                            .is_some_and(|w| (w.0 & (1_u64 << (id.0 & 63))) != 0)
                    }) {
                        return true;
                    }
                    g.iter().any(|id| {
                        let Some(&slot) = finder_slot_slice.get(id.0) else {
                            return false;
                        };
                        if slot == u16::MAX {
                            return false;
                        }
                        let fi = usize::from(slot);
                        match self.scratch.finder_cache[fi] {
                            Verdict::Matched => true,
                            Verdict::Missed => false,
                            Verdict::Pending => {
                                let hit = finders_slice[fi].0.find(src.0).is_some();
                                if hit {
                                    self.scratch.finder_cache[fi] = Verdict::Matched;
                                    if let Some(w) =
                                        self.scratch.present_bits.get_mut(id.0 >> 6_u32)
                                    {
                                        w.0 |= 1_u64 << (id.0 & 63);
                                    }
                                } else {
                                    self.scratch.finder_cache[fi] = Verdict::Missed;
                                }
                                hit
                            }
                        }
                    })
                });
                if lit_ok {
                    need_re |= !c.regex_ids.is_empty();
                } else {
                    self.scratch.admitted[cid.0] = Flag::Lowered;
                }
            }
            need_re
        });
        if need_re && let RegexScreen::Patterns(ps) = &program.regex_screen {
            self.instruments.measure(ScreenPoint::Regex.into(), || {
                self.scratch.regex_cache.clear();
                self.scratch
                    .regex_cache
                    .resize(ps.len(), Verdict::Pending);
                for &cid in &program.screened_clauses {
                    if self.scratch.admitted[cid.0] == Flag::Lowered {
                        continue;
                    }
                    let c = &program.clauses[cid.0];
                    if c.regex_ids.is_empty() {
                        continue;
                    }
                    if !c.regex_ids.iter().all(|id| {
                        let Some(&cur) = self.scratch.regex_cache.get(id.0) else {
                            return false;
                        };
                        if cur != Verdict::Pending {
                            return cur == Verdict::Matched;
                        }
                        let m = ps.get(id.0).is_some_and(|re| {
                            bytes::regex_screen_matches(re, src) == Flag::Raised
                        });
                        if let Some(cell) = self.scratch.regex_cache.get_mut(id.0) {
                            *cell = if m { Verdict::Matched } else { Verdict::Missed };
                        }
                        m
                    }) {
                        self.scratch.admitted[cid.0] = Flag::Lowered;
                    }
                }
            });
        }
        self.instruments.measure(ScreenPoint::Admit.into(), || {
            self.scratch.rule_has_emit.clear();
            self.scratch
                .rule_has_emit
                .resize(program.profile.rules.0, Flag::Lowered);
            for (c, &ok) in program.clauses.iter().zip(&self.scratch.admitted) {
                if ok == Flag::Raised
                    && !matches!(
                        c.extent,
                        MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
                    )
                    && let Some(slot) = self.scratch.rule_has_emit.get_mut(c.rule.0)
                {
                    *slot = Flag::Raised;
                }
            }
            let base = &program.base_admit;
            self.scratch.admitted_bits.clear();
            self.scratch
                .admitted_bits
                .extend(base.admitted_bits.iter().copied().map(BitWord));
            self.scratch.file_descend = base.descend_bits;
            self.scratch.descend_unknown = base.descend_unknown;
            self.scratch.has_token_roots = base.has_token_roots;
            self.scratch.needs_tokens = base.needs_tokens;
            self.scratch.needs_cfg = base.needs_cfg;
            self.scratch.file_needs_ancestors = base.needs_ancestors;
            let mut any = base.any_unscreened;
            let dw = base.descend_words;
            for &cid in &program.screened_clauses {
                if self.scratch.admitted[cid.0] != Flag::Raised {
                    continue;
                }
                let c = &program.clauses[cid.0];
                let is_exclude = matches!(
                    c.extent,
                    MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
                );
                if is_exclude {
                    if self.scratch.rule_has_emit.get(c.rule.0) != Some(&Flag::Raised) {
                        self.scratch.admitted[cid.0] = Flag::Lowered;
                    } else {
                        if c.needs_tokens == Flag::Raised {
                            self.scratch.needs_tokens = Flag::Raised;
                        }
                        if c.needs_cfg == Flag::Raised {
                            self.scratch.needs_cfg = Flag::Raised;
                        }
                    }
                    continue;
                }
                any = Flag::Raised;
                if let Some(w) = self.scratch.admitted_bits.get_mut(cid.0 >> 6_u32) {
                    w.0 |= 1_u64 << (cid.0 & 63);
                }
                for w in 0..dw {
                    self.scratch.file_descend.0[w] |= c.descend_bits.0[w];
                }
                if c.descend_unknown == Flag::Raised {
                    self.scratch.descend_unknown = Flag::Raised;
                }
                if matches!(c.token_root, TokenRootPresence::Token(_)) {
                    self.scratch.has_token_roots = Flag::Raised;
                }
                if c.needs_tokens == Flag::Raised {
                    self.scratch.needs_tokens = Flag::Raised;
                }
                if c.needs_cfg == Flag::Raised {
                    self.scratch.needs_cfg = Flag::Raised;
                }
                if c.needs_ancestors == Flag::Raised {
                    self.scratch.file_needs_ancestors = Flag::Raised;
                }
            }
            any
        })
    }

    #[inline]
    fn file_flags(&self) -> FileScreenFlags {
        FileScreenFlags {
            file_descend: self.scratch.file_descend,
            descend_unknown: self.scratch.descend_unknown,
            has_token_roots: self.scratch.has_token_roots,
            needs_tokens: self.scratch.needs_tokens,
            needs_cfg: self.scratch.needs_cfg,
            file_needs_ancestors: self.scratch.file_needs_ancestors,
        }
    }

    #[inline]
    fn active_view(&self) -> ActiveScreenView<'_> {
        ActiveScreenView {
            admitted: &self.scratch.admitted,
            admitted_bits: &self.scratch.admitted_bits,
            active_token_roots: &self.scratch.active_token_roots,
            kind_flags: &self.scratch.kind_flags,
            trie_live: &self.scratch.trie_live,
        }
    }

    fn mark_hit_rules(&mut self, program: &DirectProgram, hits: &[DirectHit]) -> Flag {
        let mut need_exclude = Flag::Lowered;
        self.scratch.hit_rules.clear();
        self.scratch
            .hit_rules
            .resize(program.profile.rules.0, Flag::Lowered);
        for hit in hits {
            if !program.rule_exclude_clauses[hit.rule.0].is_empty() {
                self.scratch.hit_rules[hit.rule.0] = Flag::Raised;
                need_exclude = Flag::Raised;
            }
        }
        need_exclude
    }
}

/// Per-file table preparation reader borrowing the owning screener and one live syntax tree.
pub(super) struct ScreenerReader<'a, Owner, T> {
    owner: &'a mut Owner,
    tree: &'a T,
}

impl<'a, Owner, T> ScreenerReader<'a, Owner, T> {
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T) -> Self {
        Self { owner, tree }
    }
}

impl<'a, Owner, T> From<(&'a mut Owner, &'a T)> for ScreenerReader<'a, Owner, T> {
    fn from((owner, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(owner, tree)
    }
}

impl<E: EvaluatorServicePort, I: Instruments, T: SyntaxTreeServicePort>
    ScreenerTableSessionServicePort for ScreenerReader<'_, ScreenerService<E, I>, T>
{
    fn prepare_tables(&mut self, program: &DirectProgram) -> TokenRootPlan {
        let started = self.owner.instruments.enter(ScreenPoint::Prepare.into());
        let token_plan = {
            let d = &mut self.owner.scratch;
            let (mut ct, mut tm, mut tw) = (Flag::Lowered, KindMask::default(), false);
            d.active_token_roots.clear();
            if d.has_token_roots == Flag::Raised {
                for (idx, c) in program.clauses.iter().enumerate() {
                    let TokenRootPresence::Token(tr) = &c.token_root else {
                        continue;
                    };
                    let admitted = d
                        .admitted_bits
                        .get(idx >> 6_u32)
                        .is_some_and(|w| (w.0 & (1_u64 << (idx & 63))) != 0);
                    if !admitted {
                        continue;
                    }
                    let mut active = false;
                    if tr.kinds.is_empty() {
                        ct = Flag::Raised;
                        tw = true;
                        active = true;
                    } else {
                        for &k in &tr.kinds {
                            if self.tree.has_token_kind(k) == Flag::Raised {
                                ct = Flag::Raised;
                                tm.extend([k]);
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
            TokenRootPlan {
                check_tokens: ct,
                selection,
            }
        };
        let base = &program.base_admit;
        self.owner.scratch.trie_live.clear();
        self.owner
            .scratch
            .trie_live
            .extend_from_slice(&base.trie_live);
        self.owner.scratch.kind_flags.clear();
        self.owner
            .scratch
            .kind_flags
            .extend(base.kind_flags.iter().copied().map(KindFlagBits));
        self.owner.scratch.kind_tok_scratch.clear();
        self.owner
            .scratch
            .kind_tok_scratch
            .extend(base.kind_tok_counts.iter().copied().map(KindTokCount));
        for delta in &base.screened_deltas {
            if self.owner.bit_is_set(delta.clause) == Flag::Lowered {
                continue;
            }
            for &nid in &delta.trie_nodes {
                self.owner.scratch.trie_live[nid as usize] = Flag::Raised;
            }
            for &k16 in &delta.kinds {
                let kidx = usize::from(k16);
                self.owner.scratch.kind_flags[kidx].0 |= KF_ACTIVE;
                if delta.root_needs_tokens == Flag::Raised {
                    self.owner.scratch.kind_tok_scratch[kidx].0 = self
                        .owner
                        .scratch
                        .kind_tok_scratch[kidx]
                        .0
                        .saturating_add(1);
                }
                if delta.reuses_root_tokens == Flag::Raised
                    || self.owner.scratch.kind_tok_scratch[kidx].0 >= 2
                {
                    self.owner.scratch.kind_flags[kidx].0 |= KF_CACHE_TOKS;
                }
            }
        }
        for (kidx, kf) in self.owner.scratch.kind_flags.iter_mut().enumerate() {
            let desc_bit = if kidx < 1024 {
                (self.owner.scratch.file_descend.0[kidx >> 6_u32] & (1_u64 << (kidx & 63))) != 0
            } else {
                self.owner.scratch.descend_unknown == Flag::Raised
            };
            if desc_bit {
                kf.0 |= KF_DESCEND;
            }
        }
        self.owner.instruments.leave(started, &[]);
        token_plan
    }

    fn prepare_exclude_tables(&mut self, program: &DirectProgram) -> ExcludePlan {
        let started = self
            .owner
            .instruments
            .enter(ScreenPoint::PrepareExclude.into());
        let base = &program.base_admit;
        let dw = base.descend_words;
        self.owner.scratch.admitted_bits.fill(BitWord(0));
        self.owner.scratch.file_descend = DescendBits::default();
        self.owner.scratch.descend_unknown = Flag::Lowered;
        self.owner.scratch.has_token_roots = Flag::Lowered;
        self.owner.scratch.file_needs_ancestors = Flag::Lowered;
        let mut any = Flag::Lowered;
        for delta in &base.exclude_deltas {
            let cid = delta.clause;
            if self.owner.scratch.admitted[cid.0] != Flag::Raised {
                continue;
            }
            let c = &program.clauses[cid.0];
            if self.owner.scratch.hit_rules.get(c.rule.0).copied() != Some(Flag::Raised) {
                continue;
            }
            any = Flag::Raised;
            if let Some(w) = self.owner.scratch.admitted_bits.get_mut(cid.0 >> 6_u32) {
                w.0 |= 1_u64 << (cid.0 & 63);
            }
            for w in 0..dw {
                self.owner.scratch.file_descend.0[w] |= c.descend_bits.0[w];
            }
            if c.descend_unknown == Flag::Raised {
                self.owner.scratch.descend_unknown = Flag::Raised;
            }
            if matches!(c.token_root, TokenRootPresence::Token(_)) {
                self.owner.scratch.has_token_roots = Flag::Raised;
            }
            if c.needs_ancestors == Flag::Raised {
                self.owner.scratch.file_needs_ancestors = Flag::Raised;
            }
        }
        if any == Flag::Lowered {
            self.owner.instruments.leave(started, &[]);
            return ExcludePlan::Inactive;
        }
        self.owner.scratch.trie_live.fill(Flag::Lowered);
        self.owner.scratch.kind_flags.fill(KindFlagBits(0));
        self.owner.scratch.kind_tok_scratch.fill(KindTokCount(0));
        for delta in &base.exclude_deltas {
            if self.owner.bit_is_set(delta.clause) == Flag::Lowered {
                continue;
            }
            for &nid in &delta.trie_nodes {
                self.owner.scratch.trie_live[nid as usize] = Flag::Raised;
            }
            for &k16 in &delta.kinds {
                let kidx = usize::from(k16);
                self.owner.scratch.kind_flags[kidx].0 |= KF_ACTIVE;
                if delta.root_needs_tokens == Flag::Raised {
                    self.owner.scratch.kind_tok_scratch[kidx].0 = self
                        .owner
                        .scratch
                        .kind_tok_scratch[kidx]
                        .0
                        .saturating_add(1);
                }
                if delta.reuses_root_tokens == Flag::Raised
                    || self.owner.scratch.kind_tok_scratch[kidx].0 >= 2
                {
                    self.owner.scratch.kind_flags[kidx].0 |= KF_CACHE_TOKS;
                }
            }
        }
        for (kidx, kf) in self.owner.scratch.kind_flags.iter_mut().enumerate() {
            let desc_bit = if kidx < 1024 {
                (self.owner.scratch.file_descend.0[kidx >> 6_u32] & (1_u64 << (kidx & 63))) != 0
            } else {
                self.owner.scratch.descend_unknown == Flag::Raised
            };
            if desc_bit {
                kf.0 |= KF_DESCEND;
            }
        }
        let token_plan = {
            let d = &mut self.owner.scratch;
            let (mut ct, mut tm, mut tw) = (Flag::Lowered, KindMask::default(), false);
            d.active_token_roots.clear();
            if d.has_token_roots == Flag::Raised {
                for (idx, c) in program.clauses.iter().enumerate() {
                    let TokenRootPresence::Token(tr) = &c.token_root else {
                        continue;
                    };
                    let admitted = d
                        .admitted_bits
                        .get(idx >> 6_u32)
                        .is_some_and(|w| (w.0 & (1_u64 << (idx & 63))) != 0);
                    if !admitted {
                        continue;
                    }
                    let mut active = false;
                    if tr.kinds.is_empty() {
                        ct = Flag::Raised;
                        tw = true;
                        active = true;
                    } else {
                        for &k in &tr.kinds {
                            if self.tree.has_token_kind(k) == Flag::Raised {
                                ct = Flag::Raised;
                                tm.extend([k]);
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
            TokenRootPlan {
                check_tokens: ct,
                selection,
            }
        };
        self.owner.instruments.leave(started, &[]);
        ExcludePlan::Active(token_plan)
    }
}
