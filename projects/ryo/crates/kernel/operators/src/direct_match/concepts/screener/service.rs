//! Profiled `ScreenerServicePort` implementation.

mod bytes;
mod screen;
mod tables;
mod token_plan;

use super::constants::{
    POINT_ADMIT, POINT_FILE_GUARDS, POINT_LITERAL, POINT_PREPARE, POINT_PREPARE_EXCLUDE,
    POINT_REGEX,
};
use super::interface::ScreenerServicePort;
use super::types::{
    ActiveScreenView, CtrlMaskCache, MaxLineLenCache, ScreenWorkerScratch, Verdict,
};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::schema::{
    ClauseId, DescendBits, DirectHit, DirectProgram, FileContext, FileScreenFlags, SourceBytes,
};
use instrumentation::{Instruments, PointName};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{ByteSpan, Flag};

/// Maximum retained capacity for per-rule hit tracking buffers across files.
const HIT_RULES_RETAIN_CAP: usize = 512;
/// Maximum retained capacity for Phase-1 hit span buffers across files.
const EXCLUDE_SPANS_RETAIN_CAP: usize = 256;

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

impl ScreenWorkerScratch {
    /// Test whether clause `cid` is set in `admitted_bits`.
    #[inline]
    fn bit_is_set(&self, cid: ClauseId) -> Flag {
        if self
            .admitted_bits
            .get(cid.0 >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Expose SWAR rare-control and non-ASCII scanner for unit tests.
#[cfg(test)]
pub(super) fn scan_rare_ctrl_for_test(src: SourceBytes<'_>) -> (u32, Flag) {
    bytes::scan_rare_ctrl_and_non_ascii(src)
}

/// Stateful per-worker file screener and table preparer.
pub(super) struct ScreenerService<E, I> {
    /// Predicate evaluator used for file-path guards.
    eval: E,
    /// Performance instrumentation recorder.
    instruments: I,
    /// Reusable per-worker scratch buffers.
    scratch: ScreenWorkerScratch,
}

impl<E: EvaluatorServicePort, I: Instruments> ScreenerService<E, I> {
    /// Construct a new screener bound to `eval` and `instruments`.
    pub(super) fn new(eval: E, instruments: I) -> Self {
        Self {
            eval,
            instruments,
            scratch: ScreenWorkerScratch {
                admitted: Vec::new(),
                admitted_bits: Vec::new(),
                present_bits: Vec::new(),
                checked_bits: Vec::new(),
                lit_chunk_state: Vec::new(),
                lit_sub_state: Vec::new(),
                single_byte_cache: Vec::new(),
                ci_present_bits: Vec::new(),
                ci_chunk_scanned: Vec::new(),
                finder_cache: Vec::new(),
                regex_cache: Vec::new(),
                non_ascii_verdict: Verdict::Pending,
                rare_ctrl_mask: CtrlMaskCache::Pending,
                max_line_len: MaxLineLenCache::Pending,
                backslash_verdict: Verdict::Pending,
                file_descend: DescendBits::empty(),
                descend_unknown: Flag::Lowered,
                has_token_roots: Flag::Lowered,
                needs_tokens: Flag::Lowered,
                needs_cfg: Flag::Lowered,
                file_needs_ancestors: Flag::Lowered,
                active_token_roots: Vec::new(),
                active_flat_token_roots: Vec::new(),
                active_tok_spans: Vec::new(),
                has_exact_tok_spans: Flag::Lowered,
                exclude_hit_spans: Vec::new(),
                exclude_rule_hits: Vec::new(),
                exclude_spans_exact: Flag::Lowered,
                has_exclude_hit_spans: Flag::Lowered,
                has_exclude_rule_hits: Flag::Lowered,
                tok_precheck: Vec::new(),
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
                kind_tok_scratch: Vec::new(),
                trie_live: Vec::new(),
                cached_tables_program: 0,
                cached_delta_words: Vec::new(),
                cached_extra_descend: DescendBits::empty(),
                cached_descend_unknown: Flag::Lowered,
                rule_has_emit: Vec::new(),
                hit_rules: Vec::new(),
            },
        }
    }

    /// Inspect the cached `BaseAdmitState::program_id` stored in worker scratch (unit tests only).
    #[cfg(test)]
    pub(super) const fn cached_tables_program_for_test(&self) -> u64 {
        self.scratch.cached_tables_program
    }

    /// Reset Phase-1 hit tracking buffers while capping retained capacities.
    fn reset_hit_buffers(&mut self, rule_count: usize) {
        self.scratch.hit_rules.clear();
        let rule_cap = HIT_RULES_RETAIN_CAP.max(rule_count);
        if self.scratch.hit_rules.capacity() > rule_cap {
            self.scratch.hit_rules.shrink_to(rule_cap);
        }
        self.scratch.hit_rules.resize(rule_count, Flag::Lowered);
        self.scratch.exclude_hit_spans.clear();
        if self.scratch.exclude_hit_spans.capacity() > EXCLUDE_SPANS_RETAIN_CAP {
            self.scratch
                .exclude_hit_spans
                .shrink_to(EXCLUDE_SPANS_RETAIN_CAP);
        }
        self.scratch.exclude_rule_hits.clear();
        if self.scratch.exclude_rule_hits.capacity() > EXCLUDE_SPANS_RETAIN_CAP {
            self.scratch
                .exclude_rule_hits
                .shrink_to(EXCLUDE_SPANS_RETAIN_CAP);
        }
        self.scratch.has_exclude_hit_spans = Flag::Lowered;
        self.scratch.has_exclude_rule_hits = Flag::Lowered;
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
        let any_guarded = self
            .instruments
            .measure(ScreenPoint::FileGuards.into(), || {
                screen::run_file_guards(&self.eval, &mut self.scratch, program, file)
            });
        if any_guarded == Flag::Lowered {
            screen::clear_screen_state(&mut self.scratch, program);
            return Flag::Lowered;
        }
        let need_re = self.instruments.measure(ScreenPoint::Literal.into(), || {
            screen::run_literal_screen(&mut self.scratch, program, src)
        });
        if need_re == Flag::Raised {
            self.instruments.measure(ScreenPoint::Regex.into(), || {
                screen::run_regex_screen(&mut self.scratch, program, src);
            });
        }
        self.instruments.measure(ScreenPoint::Admit.into(), || {
            screen::run_admit_merge(&mut self.scratch, program)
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
            active_flat_token_roots: &self.scratch.active_flat_token_roots,
            active_tok_spans: &self.scratch.active_tok_spans,
            has_exact_tok_spans: self.scratch.has_exact_tok_spans,
            exclude_hit_spans: &self.scratch.exclude_hit_spans,
            has_exclude_hit_spans: self.scratch.has_exclude_hit_spans,
            exclude_rule_hits: &self.scratch.exclude_rule_hits,
            has_exclude_rule_hits: self.scratch.has_exclude_rule_hits,
            kind_flags: &self.scratch.kind_flags,
            trie_live: &self.scratch.trie_live,
        }
    }

    fn mark_hit_rules(&mut self, program: &DirectProgram, hits: &[DirectHit]) -> Flag {
        let mut need_exclude = Flag::Lowered;
        self.reset_hit_buffers(program.profile.rules.0);
        self.scratch.exclude_spans_exact = Flag::Lowered;
        for hit in hits {
            let has_excludes = program
                .body
                .rule_exclude_clauses
                .get(hit.rule.0)
                .is_some_and(|clauses| !clauses.is_empty());
            if has_excludes {
                if let Some(slot) = self.scratch.hit_rules.get_mut(hit.rule.0) {
                    *slot = Flag::Raised;
                }
                need_exclude = Flag::Raised;
            }
        }
        need_exclude
    }

    fn mark_hit_rules_with_spans(&mut self, program: &DirectProgram, hits: &[DirectHit]) -> Flag {
        let mut need_exclude = Flag::Lowered;
        self.reset_hit_buffers(program.profile.rules.0);
        self.scratch.exclude_spans_exact = Flag::Raised;
        for hit in hits {
            let has_excludes = program
                .body
                .rule_exclude_clauses
                .get(hit.rule.0)
                .is_some_and(|clauses| !clauses.is_empty());
            if has_excludes {
                if let Some(slot) = self.scratch.hit_rules.get_mut(hit.rule.0) {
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
                self.scratch.exclude_hit_spans.push(span);
                self.scratch.exclude_rule_hits.push((hit.rule, span));
            }
        }
        if !self.scratch.exclude_hit_spans.is_empty() {
            self.scratch
                .exclude_hit_spans
                .sort_unstable_by_key(|span| (span.start.0, span.end.0));
            self.scratch.exclude_hit_spans.dedup();
            self.scratch
                .exclude_rule_hits
                .sort_unstable_by_key(|(rule, span)| (rule.0, span.start.0, span.end.0));
            self.scratch.exclude_rule_hits.dedup();
        }
        need_exclude
    }
}

/// Per-file table preparation reader borrowing the owning screener and one live syntax tree.
pub(super) struct ScreenerReader<'a, Owner, T> {
    /// Mutable borrow of the owning screener service.
    owner: &'a mut Owner,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
}

impl<'a, Owner, T> ScreenerReader<'a, Owner, T> {
    /// Bind a screener service and syntax tree for one file walk.
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T) -> Self {
        Self { owner, tree }
    }
}

impl<'a, Owner, T> From<(&'a mut Owner, &'a T)> for ScreenerReader<'a, Owner, T> {
    fn from((owner, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(owner, tree)
    }
}
