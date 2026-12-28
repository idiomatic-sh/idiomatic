//! Stateless profiled `ScreenerServicePort` implementation.

mod bytes;
mod screen;
mod tables;
mod token_plan;

use super::constants::{
    POINT_ADMIT, POINT_FILE_GUARDS, POINT_LITERAL, POINT_PREPARE, POINT_PREPARE_EXCLUDE,
    POINT_REGEX,
};
use super::interface::ScreenerServicePort;
use super::types::{ActiveScreenView, LexicalRootPlan, ScreenWorkerScratch, ScreenerScratch};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::schema::{
    ClauseId, DirectHit, DirectProgram, FileContext, FileScreenFlags, RuleOrdinal, SourceBytes,
};
use instrumentation::{Instruments, PointName};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::{ByteSpan, Flag};

/// Sort and deduplicate byte spans ascending by `(start, end)`.
///
/// Kept non-generic so `core::slice::sort` is instantiated once across all `Instruments` kits.
pub(super) fn sort_dedup_spans(spans: &mut Vec<ByteSpan>) {
    spans.sort_unstable_by_key(|span| (span.start.0, span.end.0));
    spans.dedup();
}

/// Sort and deduplicate `(RuleOrdinal, ByteSpan)` pairs ascending by `(rule, start, end)`.
///
/// Kept non-generic so `core::slice::sort` is instantiated once across all `Instruments` kits.
fn sort_dedup_rule_spans(hits: &mut Vec<(RuleOrdinal, ByteSpan)>) {
    hits.sort_unstable_by_key(|(rule, span)| (rule.0, span.start.0, span.end.0));
    hits.dedup();
}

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

/// Expose unified SWAR `FileByteProfile` scanner for unit tests.
#[cfg(test)]
pub(super) fn scan_byte_profile_for_test(
    src: SourceBytes<'_>,
    track_line_len: Flag,
) -> (u32, Flag, usize) {
    bytes::scan_full_byte_profile_for_test(src, track_line_len)
}

/// Inspect how many bytes `FileByteProfile` scanned during the most recent `screen_file` call (unit tests only).
#[cfg(test)]
pub(super) const fn byte_profile_scanned_up_to_for_test(scratch: &ScreenerScratch) -> usize {
    scratch.0.byte_profile.scanned_up_to
}

/// Reset Phase-1 hit tracking buffers in `scratch` while capping retained capacities.
fn reset_hit_buffers(scratch: &mut ScreenWorkerScratch, rule_count: usize) {
    scratch.hit_rules.clear();
    let rule_cap = HIT_RULES_RETAIN_CAP.max(rule_count);
    if scratch.hit_rules.capacity() > rule_cap {
        scratch.hit_rules.shrink_to(rule_cap);
    }
    scratch.hit_rules.resize(rule_count, Flag::Lowered);
    scratch.exclude_hit_spans.clear();
    if scratch.exclude_hit_spans.capacity() > EXCLUDE_SPANS_RETAIN_CAP {
        scratch
            .exclude_hit_spans
            .shrink_to(EXCLUDE_SPANS_RETAIN_CAP);
    }
    scratch.exclude_rule_hits.clear();
    if scratch.exclude_rule_hits.capacity() > EXCLUDE_SPANS_RETAIN_CAP {
        scratch
            .exclude_rule_hits
            .shrink_to(EXCLUDE_SPANS_RETAIN_CAP);
    }
    scratch.has_exclude_hit_spans = Flag::Lowered;
    scratch.has_exclude_rule_hits = Flag::Lowered;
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
        = ScreenerReader<'a, Self, T>
    where
        Self: 'a;

    fn new_scratch(&self) -> ScreenerScratch {
        ScreenerScratch::empty()
    }

    fn screen_file(
        &self,
        scratch: &mut ScreenerScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        let any_guarded = self
            .instruments
            .measure(ScreenPoint::FileGuards.into(), || {
                screen::run_file_guards(&self.eval, &mut scratch.0, program, file)
            });
        if any_guarded == Flag::Lowered {
            screen::clear_screen_state(&mut scratch.0, program);
            return Flag::Lowered;
        }
        let need_re = self.instruments.measure(ScreenPoint::Literal.into(), || {
            screen::run_literal_screen(&mut scratch.0, program, src)
        });
        if need_re == Flag::Raised {
            self.instruments.measure(ScreenPoint::Regex.into(), || {
                screen::run_regex_screen(&mut scratch.0, program, src);
            });
        }
        self.instruments.measure(ScreenPoint::Admit.into(), || {
            screen::run_admit_merge(&mut scratch.0, program)
        })
    }

    #[inline]
    fn file_flags(&self, scratch: &ScreenerScratch) -> FileScreenFlags {
        FileScreenFlags {
            file_descend: scratch.0.file_descend,
            descend_unknown: scratch.0.descend_unknown,
            has_token_roots: scratch.0.has_token_roots,
            needs_tokens: scratch.0.needs_tokens,
            needs_cfg: scratch.0.needs_cfg,
            file_needs_ancestors: scratch.0.file_needs_ancestors,
        }
    }

    #[inline]
    fn active_view<'a>(&self, scratch: &'a ScreenerScratch) -> ActiveScreenView<'a> {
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
        scratch: &mut ScreenerScratch,
        program: &DirectProgram,
        hits: &[DirectHit],
    ) -> Flag {
        let mut need_exclude = Flag::Lowered;
        reset_hit_buffers(&mut scratch.0, program.profile.rules.0);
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
        scratch: &mut ScreenerScratch,
        program: &DirectProgram,
        hits: &[DirectHit],
    ) -> Flag {
        let mut need_exclude = Flag::Lowered;
        reset_hit_buffers(&mut scratch.0, program.profile.rules.0);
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
                scratch.0.exclude_rule_hits.push((hit.rule, span));
            }
        }
        if !scratch.0.exclude_hit_spans.is_empty() {
            sort_dedup_spans(&mut scratch.0.exclude_hit_spans);
            sort_dedup_rule_spans(&mut scratch.0.exclude_rule_hits);
        }
        need_exclude
    }

    fn prepare_lexical_tables<L>(
        &self,
        scratch: &mut ScreenerScratch,
        lexical: &L,
        program: &DirectProgram,
        _source: SourceBytes<'_>,
    ) -> LexicalRootPlan
    where
        L: LexicalFileServicePort,
    {
        let started = self.instruments.enter(ScreenPoint::Prepare.into());
        let plan = tables::prepare_lexical_only(lexical, &mut scratch.0, program);
        self.instruments.leave(started, &[]);
        plan
    }
}

/// Per-file table preparation reader borrowing the stateless screener, worker scratch, and live tree.
pub(super) struct ScreenerReader<'a, Owner, T> {
    /// Immutable borrow of the owning screener service.
    owner: &'a Owner,
    /// Reusable per-worker screening scratch buffers.
    scratch: &'a mut ScreenerScratch,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
}

impl<'a, Owner, T> ScreenerReader<'a, Owner, T> {
    /// Bind a screener service, worker scratch, and syntax tree for one file walk.
    pub(super) fn with(owner: &'a Owner, scratch: &'a mut ScreenerScratch, tree: &'a T) -> Self {
        Self {
            owner,
            scratch,
            tree,
        }
    }
}

impl<'a, Owner, T> From<(&'a Owner, &'a mut ScreenerScratch, &'a T)>
    for ScreenerReader<'a, Owner, T>
{
    fn from((owner, scratch, tree): (&'a Owner, &'a mut ScreenerScratch, &'a T)) -> Self {
        Self::with(owner, scratch, tree)
    }
}
