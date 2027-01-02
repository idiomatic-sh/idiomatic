//! Stateless profiled `ScreenerServicePort` implementation.

use super::constants::{
    POINT_ADMIT, POINT_FILE_GUARDS, POINT_LITERAL, POINT_PREPARE, POINT_PREPARE_EXCLUDE,
    POINT_REGEX,
};
use super::interface::{
    ScreenerLexicalSessionServicePort, ScreenerServicePort, ScreenerTableSessionServicePort,
};
#[cfg(test)]
use super::types::ByteProfileSnapshot;
use super::types::{
    ActiveScreenView, AsciiByteMask, ControlByteMask, ExcludePlan, FileByteProfile, HighByteMask,
    LexicalRootPlan, LineLen, NonAsciiState, ProgramCacheId, RawBitMask, RuleHitSpan,
    ScreenByteOffset, ScreenRuleCount, ScreenScratch, ScreenWorkerScratch, TablePrepareCtx,
    TokenRootPlan, WordIndex,
};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::vm_ir::schema::{DESCEND_BITS_EMPTY, SourceBytes};
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, FileScreenFlags};
use instrumentation::{Instruments, PointName};
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK,
    FileSemanticSummary, KindMask, MaskAvailability, SyntaxTokenList, TokenKindMasks,
};
use ryo_language::{ByteSpan, Flag, KindBits};

mod bytes;
mod bytes_regex;
mod precheck_bucket;
mod screen;
mod tables;
mod tables_effective_trie;
mod tables_screens;
mod token_plan;
mod token_plan_owner;
mod trie_eval;

/// Maximum retained capacity for per-rule hit tracking buffers across files.
const HIT_RULES_RETAIN_CAP: usize = 512;
/// Maximum retained capacity for Phase-1 hit span buffers across files.
const EXCLUDE_SPANS_RETAIN_CAP: usize = 256;
/// Bit shift converting a clause index into its 64-bit word index.
const WORD_SHIFT: u32 = 6;

/// Instrumentation phase identifiers emitted by `ScreenerService`.
enum ScreenPoint {
    /// File-path guard evaluation stage.
    FileGuards,
    /// Multi-needle literal pre-screening stage.
    Literal,
    /// File-wide regex pre-screening stage.
    Regex,
    /// Clause admission bitset and file-flag merge stage.
    Admit,
    /// Phase-1 post-parse table preparation stage.
    Prepare,
    /// Phase-2 exclude table preparation stage.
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

impl FileByteProfile {
    /// Construct an empty unscanned byte profile.
    #[inline]
    pub(super) const fn empty() -> Self {
        Self {
            ascii_checked: AsciiByteMask(0),
            ascii_present: AsciiByteMask(0),
            non_ascii: NonAsciiState::Unchecked,
            ctrl_high_scanned: Flag::Lowered,
            rare_ctrl_mask: ControlByteMask(0),
            present_high: HighByteMask(0),
            line_len_cursor: ScreenByteOffset(0),
            max_line_len: LineLen(0),
            line_len_exhausted: Flag::Lowered,
            scanned_up_to: ScreenByteOffset(0),
        }
    }
}

impl ScreenWorkerScratch {
    /// Allocate fresh empty per-worker screening scratch buffers.
    fn empty() -> Self {
        Self {
            admitted: Vec::new(),
            admitted_bits: Vec::new(),
            present_bits: Vec::new(),
            checked_bits: Vec::new(),
            lit_chunk_state: Vec::new(),
            lit_sub_state: Vec::new(),
            ci_present_bits: Vec::new(),
            ci_chunk_scanned: Vec::new(),
            regex_cache: Vec::new(),
            byte_profile: FileByteProfile::empty(),
            file_descend: DESCEND_BITS_EMPTY,
            descend_unknown: Flag::Lowered,
            has_token_roots: Flag::Lowered,
            needs_tokens: Flag::Lowered,
            needs_cfg: Flag::Lowered,
            file_needs_ancestors: Flag::Lowered,
            file_guards_matched: Flag::Lowered,
            active_token_roots: Vec::new(),
            active_flat_token_roots: Vec::new(),
            active_tok_spans: Vec::new(),
            has_exact_tok_spans: Flag::Lowered,
            exclude_hit_spans: Vec::new(),
            exclude_rule_hits: Vec::new(),
            exclude_spans_exact: Flag::Lowered,
            has_exclude_hit_spans: Flag::Lowered,
            has_exclude_rule_hits: Flag::Lowered,
            tok_precheck: SyntaxTokenList(Vec::new()),
            tok_clause_survived: Vec::new(),
            tok_clause_precheck: Vec::new(),
            precheck_live_chunks: Vec::new(),
            precheck_kind_range: Vec::new(),
            precheck_touched_chunks: Vec::new(),
            precheck_owner_by_kind: Vec::new(),
            precheck_touched_owners: Vec::new(),
            precheck_live_any_chunks: Vec::new(),
            precheck_line_starts: Vec::new(),
            kind_flags: Vec::new(),
            effective_kind_trie: Vec::new(),
            kind_tok_scratch: Vec::new(),
            trie_live: Vec::new(),
            cached_tables_program: ProgramCacheId(0),
            cached_delta_words: Vec::new(),
            cached_extra_descend: DESCEND_BITS_EMPTY,
            cached_descend_unknown: Flag::Lowered,
            rule_has_emit: Vec::new(),
            hit_rules: Vec::new(),
            last_semantic_summary: FileSemanticSummary::Unsupported,
            has_any_active_clauses: Flag::Lowered,
        }
    }

    /// Sort and deduplicate `exclude_hit_spans` and `exclude_rule_hits`.
    fn sort_dedup_exclude_hits(&mut self) {
        self.exclude_hit_spans
            .sort_unstable_by_key(|span| (span.start.0, span.end.0));
        self.exclude_hit_spans.dedup();
        self.exclude_rule_hits
            .sort_unstable_by_key(|hit| (hit.rule.0, hit.span.start.0, hit.span.end.0));
        self.exclude_rule_hits.dedup();
    }

    /// Reset Phase-1 hit tracking buffers while capping retained capacities.
    fn reset_hit_buffers(&mut self, rule_count: ScreenRuleCount) {
        self.hit_rules.clear();
        let rule_cap = HIT_RULES_RETAIN_CAP.max(rule_count.0);
        if self.hit_rules.capacity() > rule_cap {
            self.hit_rules.shrink_to(rule_cap);
        }
        self.hit_rules.resize(rule_count.0, Flag::Lowered);
        self.exclude_hit_spans.clear();
        if self.exclude_hit_spans.capacity() > EXCLUDE_SPANS_RETAIN_CAP {
            self.exclude_hit_spans.shrink_to(EXCLUDE_SPANS_RETAIN_CAP);
        }
        self.exclude_rule_hits.clear();
        if self.exclude_rule_hits.capacity() > EXCLUDE_SPANS_RETAIN_CAP {
            self.exclude_rule_hits.shrink_to(EXCLUDE_SPANS_RETAIN_CAP);
        }
        self.has_exclude_hit_spans = Flag::Lowered;
        self.has_exclude_rule_hits = Flag::Lowered;
    }
}

/// Expose unified SWAR `FileByteProfile` scanner for unit tests.
#[cfg(test)]
pub(super) fn scan_byte_profile_for_test(
    src: SourceBytes<'_>,
    track_line_len: Flag,
) -> ByteProfileSnapshot {
    let mut profile = FileByteProfile::empty();
    profile.scan_full_for_test(src, track_line_len)
}

/// Inspect how many bytes `FileByteProfile` scanned during the most recent `screen_file` call (unit tests only).
#[cfg(test)]
pub(super) const fn byte_profile_scanned_up_to_for_test(
    scratch: &ScreenScratch,
) -> ScreenByteOffset {
    scratch.0.byte_profile.scanned_up_to
}

/// Inspect the cached `BaseAdmitState::program_id` stored in worker scratch (unit tests only).
#[cfg(test)]
pub(super) const fn cached_tables_program_for_test(scratch: &ScreenScratch) -> ProgramCacheId {
    scratch.0.cached_tables_program
}

/// Stateless file screener and table preparer retaining only evaluator and instrumentation ports.
pub(super) struct ScreenerService<E, I> {
    /// Predicate evaluator used for file-path guards.
    eval: E,
    /// Performance instrumentation recorder.
    instruments: I,
}

impl<E: EvaluatorServicePort, I: Instruments> ScreenerService<E, I> {
    /// Construct a new stateless screener bound to `eval` and `instruments`.
    pub(super) const fn new(eval: E, instruments: I) -> Self {
        Self { eval, instruments }
    }
}

impl<E: EvaluatorServicePort, I: Instruments> ScreenerServicePort for ScreenerService<E, I> {
    type TableSession<'a, T: SyntaxTreeServicePort + 'a>
        = ScreenerTableReader<'a, Self, T>
    where
        Self: 'a;

    type LexicalSession<'a, L: LexicalFileServicePort + 'a>
        = ScreenerLexicalReader<'a, Self, L>
    where
        Self: 'a;

    fn new_scratch(&self) -> ScreenScratch {
        ScreenScratch(ScreenWorkerScratch::empty())
    }

    fn screen_file(
        &self,
        scratch: &mut ScreenScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        let any_guarded = self
            .instruments
            .measure(ScreenPoint::FileGuards.into(), || {
                self.run_file_guards(&mut scratch.0, program, file)
            });
        scratch.0.file_guards_matched = any_guarded;
        if any_guarded == Flag::Lowered {
            scratch.0.clear_screen_state(program);
            return Flag::Lowered;
        }
        let need_re = self.instruments.measure(ScreenPoint::Literal.into(), || {
            scratch.0.run_literal_screen(program, src)
        });
        if need_re == Flag::Raised {
            self.instruments.measure(ScreenPoint::Regex.into(), || {
                scratch.0.run_regex_screen(program, src);
            });
        }
        self.instruments.measure(ScreenPoint::Admit.into(), || {
            scratch.0.run_admit_merge(program)
        })
    }

    #[inline]
    fn file_flags(&self, scratch: &ScreenScratch) -> FileScreenFlags {
        FileScreenFlags {
            file_descend: scratch.0.file_descend,
            descend_unknown: scratch.0.descend_unknown,
            has_token_roots: scratch.0.has_token_roots,
            needs_tokens: scratch.0.needs_tokens,
            needs_cfg: scratch.0.needs_cfg,
            file_needs_ancestors: scratch.0.file_needs_ancestors,
            file_guards_matched: scratch.0.file_guards_matched,
        }
    }

    #[inline]
    fn active_view<'a>(&self, scratch: &'a ScreenScratch) -> ActiveScreenView<'a> {
        ActiveScreenView {
            admitted: &scratch.0.admitted,
            admitted_bits: &scratch.0.admitted_bits,
            active_token_roots: &scratch.0.active_token_roots,
            active_flat_token_roots: &scratch.0.active_flat_token_roots,
            active_tok_spans: &scratch.0.active_tok_spans,
            has_exact_tok_spans: scratch.0.has_exact_tok_spans,
            exclude_hit_spans: &scratch.0.exclude_hit_spans,
            has_exclude_hit_spans: scratch.0.has_exclude_hit_spans,
            exclude_rule_hits: &scratch.0.exclude_rule_hits,
            has_exclude_rule_hits: scratch.0.has_exclude_rule_hits,
            kind_flags: &scratch.0.kind_flags,
            effective_kind_trie: &scratch.0.effective_kind_trie,
            trie_live: &scratch.0.trie_live,
            last_semantic_summary: scratch.0.last_semantic_summary,
            has_any_active_clauses: scratch.0.has_any_active_clauses,
        }
    }

    fn mark_hit_rules(
        &self,
        scratch: &mut ScreenScratch,
        program: &DirectProgram,
        hits: &[DirectHit],
    ) -> Flag {
        let mut need_exclude = Flag::Lowered;
        scratch
            .0
            .reset_hit_buffers(ScreenRuleCount(program.profile.rules.0));
        scratch.0.exclude_spans_exact = Flag::Lowered;
        for hit in hits {
            let has_excludes = program
                .body
                .rule_exclude_clauses
                .get(hit.rule.0)
                .is_some_and(|clauses| !clauses.is_empty());
            if has_excludes {
                if let Some(slot) = scratch.0.hit_rules.get_mut(hit.rule.0) {
                    *slot = Flag::Raised;
                }
                need_exclude = Flag::Raised;
            }
        }
        need_exclude
    }

    fn mark_hit_rules_with_spans(
        &self,
        scratch: &mut ScreenScratch,
        program: &DirectProgram,
        hits: &[DirectHit],
    ) -> Flag {
        let mut need_exclude = Flag::Lowered;
        scratch
            .0
            .reset_hit_buffers(ScreenRuleCount(program.profile.rules.0));
        scratch.0.exclude_spans_exact = Flag::Raised;
        for hit in hits {
            let has_excludes = program
                .body
                .rule_exclude_clauses
                .get(hit.rule.0)
                .is_some_and(|clauses| !clauses.is_empty());
            if has_excludes {
                if let Some(slot) = scratch.0.hit_rules.get_mut(hit.rule.0) {
                    *slot = Flag::Raised;
                }
                need_exclude = Flag::Raised;
                let span = ByteSpan {
                    start: if hit.start.0 < hit.id.start.0 {
                        hit.start
                    } else {
                        hit.id.start
                    },
                    end: if hit.end.0 > hit.id.end.0 {
                        hit.end
                    } else {
                        hit.id.end
                    },
                };
                scratch.0.exclude_hit_spans.push(span);
                scratch.0.exclude_rule_hits.push(RuleHitSpan {
                    rule: hit.rule,
                    span,
                });
            }
        }
        if !scratch.0.exclude_hit_spans.is_empty() {
            scratch.0.sort_dedup_exclude_hits();
        }
        need_exclude
    }
}

/// Per-file table preparation reader borrowing the stateless screener, worker scratch, and live tree.
pub(super) struct ScreenerTableReader<'a, Owner, T> {
    /// Immutable borrow of the owning screener service.
    owner: &'a Owner,
    /// Reusable per-worker screening scratch buffers.
    scratch: &'a mut ScreenScratch,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
}

impl<'a, Owner, T> ScreenerTableReader<'a, Owner, T> {
    /// Bind a screener service, worker scratch, and syntax tree for one file walk.
    #[inline]
    pub(super) fn with(owner: &'a Owner, scratch: &'a mut ScreenScratch, tree: &'a T) -> Self {
        Self {
            owner,
            scratch,
            tree,
        }
    }
}

impl<'a, Owner, T> From<(&'a Owner, &'a mut ScreenScratch, &'a T)>
    for ScreenerTableReader<'a, Owner, T>
{
    #[inline]
    fn from((owner, scratch, tree): (&'a Owner, &'a mut ScreenScratch, &'a T)) -> Self {
        Self::with(owner, scratch, tree)
    }
}

impl<E: EvaluatorServicePort, I: Instruments, T: SyntaxTreeServicePort>
    ScreenerTableSessionServicePort for ScreenerTableReader<'_, ScreenerService<E, I>, T>
{
    fn prepare_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> TokenRootPlan {
        let started = self.owner.instruments.enter(ScreenPoint::Prepare.into());
        let mut ctx = TablePrepareCtx {
            scratch: &mut self.scratch.0,
            tree: self.tree,
        };
        let plan = ctx.prepare_emit_tables_session(program, source);
        self.owner.instruments.leave(started, &[]);
        plan
    }

    fn prepare_exclude_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> ExcludePlan {
        let started = self
            .owner
            .instruments
            .enter(ScreenPoint::PrepareExclude.into());
        let mut ctx = TablePrepareCtx {
            scratch: &mut self.scratch.0,
            tree: self.tree,
        };
        let plan = ctx.prepare_exclude_tables_session(program, source);
        self.owner.instruments.leave(started, &[]);
        plan
    }
}

/// Per-file lexical table preparation reader borrowing the stateless screener, worker scratch, and lexical file.
pub(super) struct ScreenerLexicalReader<'a, Owner, L> {
    /// Immutable borrow of the owning screener service.
    owner: &'a Owner,
    /// Reusable per-worker screening scratch buffers.
    scratch: &'a mut ScreenScratch,
    /// Borrow of the lexical-only file token stream.
    lexical: &'a L,
}

impl<'a, Owner, L> ScreenerLexicalReader<'a, Owner, L> {
    /// Bind a screener service, worker scratch, and lexical file for one rejected-file pass.
    #[inline]
    pub(super) fn with(owner: &'a Owner, scratch: &'a mut ScreenScratch, lexical: &'a L) -> Self {
        Self {
            owner,
            scratch,
            lexical,
        }
    }
}

impl<'a, Owner, L> From<(&'a Owner, &'a mut ScreenScratch, &'a L)>
    for ScreenerLexicalReader<'a, Owner, L>
{
    #[inline]
    fn from((owner, scratch, lexical): (&'a Owner, &'a mut ScreenScratch, &'a L)) -> Self {
        Self::with(owner, scratch, lexical)
    }
}

impl<Owner, L: LexicalFileServicePort> ScreenerLexicalReader<'_, Owner, L> {
    /// Query `self.lexical` for every raised bit in `word` at `word_idx`, recording present kinds in `present`.
    fn merge_lexical_word_kinds(
        &self,
        mut present: KindMask,
        word_idx: WordIndex,
        word: RawBitMask,
    ) -> KindMask {
        let mut rem = word.0;
        for _ in 0..u64::BITS {
            if rem == 0 {
                break;
            }
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Ok(raw_kind) = u16::try_from((word_idx.0 << WORD_SHIFT) | bit) {
                let kind = KindBits(raw_kind);
                if self.lexical.has_token_kind(kind) == Flag::Raised {
                    present.extend([kind]);
                }
            }
        }
        present
    }
}

impl<E: EvaluatorServicePort, I: Instruments, L: LexicalFileServicePort>
    ScreenerLexicalSessionServicePort for ScreenerLexicalReader<'_, ScreenerService<E, I>, L>
{
    fn prepare_lexical_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> LexicalRootPlan {
        let started = self.owner.instruments.enter(ScreenPoint::Prepare.into());
        let raw_masks = self.lexical.token_kind_masks();
        let resolved_masks = if raw_masks.availability == MaskAvailability::Supported {
            raw_masks
        } else {
            let query_mask = self.scratch.0.collect_lexical_query_kinds(program);
            let mut present = EMPTY_KIND_MASK;
            for (word_idx, &word) in query_mask.as_ref().iter().enumerate() {
                if word != 0 {
                    present = self.merge_lexical_word_kinds(
                        present,
                        WordIndex(word_idx),
                        RawBitMask(word),
                    );
                }
            }
            TokenKindMasks { availability: MaskAvailability::Supported, present: present, adjacent: present }
        };
        let plan = self
            .scratch
            .0
            .prepare_lexical_with_masks(program, source, resolved_masks);
        self.owner.instruments.leave(started, &[]);
        plan
    }
}
