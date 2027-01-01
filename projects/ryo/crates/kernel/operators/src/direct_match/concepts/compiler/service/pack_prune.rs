//! Screen pruning, regex-screen compaction, and comment-directive grammar compilation.

use super::super::schema::{ActionCont, ActionWork, KindScreenCoverage, TextIndexCoverage};
use super::super::types::{
    CiWordCompactor, DraftClause, UnscreenedPackNeeds, UnscreenedPackPruner,
};
use super::{profile, screening, screening_compact, search_build};
use crate::direct_match::concepts::compiler_dag_ir::schema::{ClauseIr, ScreenPruneHints};
use crate::direct_match::concepts::compiler_screening::constants::BACKSLASH_BYTES;
use crate::direct_match::concepts::compiler_screening::schema::CiChunks;
use crate::direct_match::concepts::compiler_screening::types::{
    CommentSpec, PruneOutcome, ScreenRemap,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    GROUP_AUDIT, GROUP_DISABLE, GROUP_DISABLE_FLAT, GROUP_DISABLE_SPAN, GROUP_ENABLE, GROUP_FILE,
    GROUP_FILE_ANY, GROUP_LINES, GROUP_LIST, GROUP_NAME, GROUP_NEXT, GROUP_PREV, GROUP_SAME,
    GROUP_SPAN,
};
use crate::direct_match::concepts::compiler_shape::types::{ByteBox, CompilerStr};
use crate::direct_match::concepts::compiler_trie::schema::BuiltTries;
use crate::direct_match::concepts::program_ir::schema::{
    ActiveCommentGrammar, CaptureGroupSlot, CommentDirectiveGrammar, CompiledShape, DirectiveGroups,
};
use crate::direct_match::concepts::screen_ir::schema::{RegexScreen, RegexScreenEntry, ScreenId};
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use crate::direct_match::concepts::vm_search::schema::{CompiledByteRegex, UnboundedRegexPattern};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use regex_syntax::Parser as RegexParser;
use regex_syntax::hir::{Hir, HirKind};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchElement, MatchExtent};
use ryo_relations::description::types::EscapeIntroducers;
use ryo_relations::table::types::Count;
use std::mem;

/// Returns whether a literal screen group has 1..=3 long content words suitable for lazy screening.
fn is_high_selectivity_lazy_group(group: &[ScreenId], needles: &[ByteBox]) -> Flag {
    if group.is_empty() || group.len() > 3 {
        return Flag::Lowered;
    }
    let mut real_words = 0_usize;
    for id in group {
        let Some(needle) = needles.get(id.0) else {
            return Flag::Lowered;
        };
        let word = needle.0.as_ref();
        if word.is_empty() || word == BACKSLASH_BYTES {
            continue;
        }
        if word.len() < 6 {
            return Flag::Lowered;
        }
        real_words += 1;
    }
    if real_words > 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns whether a node-root draft participates in a kind bucket where all clauses are screened.
fn draft_kind_screen_coverage(
    root: &CompiledShape,
    screened_kinds: &FxHashSet<KindBits>,
) -> KindScreenCoverage {
    if root.element != MatchElement::Node {
        return KindScreenCoverage::Partial;
    }
    for &kind in &root.kinds {
        if screened_kinds.contains(&kind) {
            return KindScreenCoverage::WholeKind;
        }
    }
    KindScreenCoverage::Partial
}

/// Returns [`Flag::Raised`] if `bucket` is non-empty and every clause in `bucket` has a literal screen.
fn bucket_all_screened(bucket: &[ClauseId], drafts: &[DraftClause]) -> Flag {
    if bucket.is_empty() {
        return Flag::Lowered;
    }
    for id in bucket {
        let Some(draft) = drafts.get(id.0) else {
            return Flag::Lowered;
        };
        if draft.clause.literal_groups.is_empty() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

impl UnscreenedPackPruner<'_> {
    /// Prunes redundant literal screens for a single draft clause.
    fn prune_draft_literals(
        &mut self,
        cid: Count,
        draft: &mut DraftClause,
        text_coverage: TextIndexCoverage,
        kind_coverage: KindScreenCoverage,
        hints: ScreenPruneHints,
    ) {
        let clause = &mut draft.clause;
        if !(draft.root.element == MatchElement::Node
            && text_coverage == TextIndexCoverage::Full
            && kind_coverage == KindScreenCoverage::Partial
            && hints.keeps_heavy_fact_screen == Flag::Lowered
            && (clause.needs_cfg == Flag::Lowered || self.pack_needs.cfg == Flag::Raised)
            && (clause.needs_tokens == Flag::Lowered || self.pack_needs.tokens == Flag::Raised))
        {
            return;
        }
        let before_lit = clause.literal_groups.len();
        if before_lit == 0 {
            return;
        }
        if hints.has_selective_root_filter == Flag::Lowered
            && hints.has_expensive_root_edge == Flag::Raised
        {
            let lazy_groups: Vec<Box<[ScreenId]>> = clause
                .literal_groups
                .iter()
                .filter(|group| is_high_selectivity_lazy_group(group, self.needles) == Flag::Raised)
                .cloned()
                .collect();
            if lazy_groups.is_empty() {
                clause.literal_groups = Box::new([]);
                self.stats.pruned_literal_clauses.0 += 1;
                self.stats.pruned_literal_groups.0 += before_lit;
            } else {
                let kept_len = lazy_groups.len();
                clause.literal_groups = lazy_groups.into_boxed_slice();
                self.lazy_recovered.extend([cid]);
                self.stats.lazy_recovered_clauses.0 += 1;
                self.stats.pruned_literal_groups.0 += before_lit.saturating_sub(kept_len);
            }
        } else {
            clause.literal_groups = Box::new([]);
            self.stats.pruned_literal_clauses.0 += 1;
            self.stats.pruned_literal_groups.0 += before_lit;
        }
    }

    /// Prunes redundant regex screens for a single draft clause.
    fn prune_draft_regexes(
        &mut self,
        draft: &mut DraftClause,
        text_coverage: TextIndexCoverage,
        kind_coverage: KindScreenCoverage,
        hints: ScreenPruneHints,
    ) {
        let clause = &mut draft.clause;
        if clause.regex_ids.is_empty()
            || draft.root.element != MatchElement::Node
            || (clause.needs_cfg == Flag::Raised && self.pack_needs.cfg == Flag::Lowered)
            || (clause.needs_tokens == Flag::Raised && self.pack_needs.tokens == Flag::Lowered)
        {
            return;
        }
        let before_re = clause.regex_ids.len();
        let tight_first_byte =
            clause.first_byte[0].count_ones() + clause.first_byte[1].count_ones() <= 4;
        let has_strong_literal = clause.literal_groups.iter().any(|group| {
            screening_compact::is_group_allowed_unscreened(group, self.needles, self.introducers)
                == Flag::Raised
        });
        if tight_first_byte || text_coverage == TextIndexCoverage::Full || has_strong_literal {
            clause.regex_ids = Box::new([]);
        } else {
            let drop_ci = kind_coverage == KindScreenCoverage::Partial
                && hints.has_expensive_root_edge == Flag::Lowered
                && hints.keeps_heavy_fact_screen == Flag::Lowered;
            let drop_general = kind_coverage == KindScreenCoverage::Partial
                && hints.keeps_heavy_fact_screen == Flag::Lowered;
            let kept: Vec<ScreenId> = clause
                .regex_ids
                .iter()
                .copied()
                .filter(|id| {
                    (!drop_general
                        || !matches!(
                            self.regex_entries.get(id.0),
                            Some(RegexScreenEntry::General(_))
                        ))
                        && (!drop_ci
                            || !matches!(
                                self.regex_entries.get(id.0),
                                Some(
                                    RegexScreenEntry::CiAscii(_)
                                        | RegexScreenEntry::CiAsciiEscape(_)
                                )
                            ))
                })
                .collect();
            clause.regex_ids = kept.into_boxed_slice();
        }
        let dropped = before_re.saturating_sub(clause.regex_ids.len());
        if dropped > 0 {
            self.stats.pruned_regex_clauses.0 += 1;
            self.stats.pruned_regex_refs.0 += dropped;
        }
    }

    /// Prunes literal and regex pre-parse screens for a single draft clause.
    fn prune_draft(
        &mut self,
        cid: Count,
        draft: &mut DraftClause,
        hints: ScreenPruneHints,
        text_coverage: TextIndexCoverage,
    ) {
        let kind_coverage = draft_kind_screen_coverage(&draft.root, &self.screened_kinds);
        self.prune_draft_literals(cid, draft, text_coverage, kind_coverage, hints);
        self.prune_draft_regexes(draft, text_coverage, kind_coverage, hints);
    }
}

/// Drops redundant pre-parse screens when unscreened clauses already force full parsing.
pub(super) fn prune_screens_for_unscreened_pack(
    drafts: &mut [DraftClause],
    clause_irs: &[ClauseIr],
    by_kind: &[Vec<ClauseId>],
    built: &BuiltTries,
    needles: &[ByteBox],
    introducers: EscapeIntroducers,
    regex_entries: &[RegexScreenEntry],
) -> PruneOutcome {
    let mut screened_kinds: FxHashSet<KindBits> = FxHashSet::with_hasher(FxBuildHasher);
    for (kidx, bucket) in by_kind.iter().enumerate() {
        if bucket_all_screened(bucket, drafts) == Flag::Raised
            && let Ok(code) = u16::try_from(kidx)
        {
            screened_kinds.extend([KindBits(code)]);
        }
    }
    let unscreened_needs_cfg = if drafts.iter().any(|draft| {
        let clause = &draft.clause;
        !matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) && clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
            && clause.needs_cfg == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let unscreened_needs_tokens = if drafts.iter().any(|draft| {
        let clause = &draft.clause;
        !matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) && clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
            && clause.needs_tokens == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let mut pruner = UnscreenedPackPruner {
        screened_kinds,
        pack_needs: UnscreenedPackNeeds {
            cfg: unscreened_needs_cfg,
            tokens: unscreened_needs_tokens,
        },
        needles,
        introducers,
        regex_entries,
        lazy_recovered: FxHashSet::with_hasher(FxBuildHasher),
        stats: profile::empty_prune_stats(),
    };
    for (idx, ((draft, ir), &is_text)) in drafts
        .iter_mut()
        .zip(clause_irs.iter())
        .zip(built.fully_text_indexed.iter())
        .enumerate()
    {
        let text_coverage = match is_text {
            Flag::Raised => TextIndexCoverage::Full,
            Flag::Lowered => TextIndexCoverage::Partial,
        };
        let hints = match ir {
            ClauseIr::Node(node_ir) => node_ir.screen_hints,
            ClauseIr::NonDag { screen_hints, .. } => *screen_hints,
        };
        pruner.prune_draft(Count(idx), draft, hints, text_coverage);
    }
    PruneOutcome {
        lazy_recovered: pruner.lazy_recovered,
        stats: pruner.stats,
    }
}

impl CiWordCompactor {
    /// Remaps case-insensitive screening word IDs in place, moving kept words out of `self.raw_ci_words`.
    fn remap_ids(&mut self, ids: &mut [ScreenId]) {
        for id in ids.iter_mut() {
            let Some(slot) = self.ci_remap.get_mut(id.0) else {
                continue;
            };
            if let ScreenRemap::Mapped(mapped) = *slot {
                *id = mapped;
            } else if let Some(raw_word) = self.raw_ci_words.get_mut(id.0) {
                let nid = ScreenId(self.kept_ci_words.len());
                self.kept_ci_words.push(ByteBox(mem::take(&mut raw_word.0)));
                *slot = ScreenRemap::Mapped(nid);
                *id = nid;
            } else {
                // Out-of-range word ID cannot occur for valid interned entries.
            }
        }
    }
}

/// Compacts live case-insensitive words and builds `RegexScreen` with individual short-circuiting general regexes.
pub(super) fn build_regex_screen(
    mut entries: Vec<RegexScreenEntry>,
    raw_ci_words: Vec<ByteBox>,
    clauses: &[CompiledClause],
) -> Result<RegexScreen, DirectCompileError> {
    if entries.is_empty() {
        return Ok(RegexScreen::Disabled);
    }
    let total = entries.len();
    let mut live_regex = vec![Flag::Lowered; total];
    for &rid in clauses.iter().flat_map(|clause| clause.regex_ids.iter()) {
        if let Some(slot) = live_regex.get_mut(rid.0) {
            *slot = Flag::Raised;
        }
    }
    let word_count = raw_ci_words.len();
    let mut compactor = CiWordCompactor {
        raw_ci_words,
        ci_remap: vec![ScreenRemap::Unmapped; word_count],
        kept_ci_words: Vec::with_capacity(word_count),
    };
    for (entry, &alive) in entries.iter_mut().zip(&live_regex) {
        if alive == Flag::Lowered {
            *entry = RegexScreenEntry::Unused;
        } else if let RegexScreenEntry::CiAscii(ids) | RegexScreenEntry::CiAsciiEscape(ids) = entry
        {
            compactor.remap_ids(ids);
        } else {
            // Specialized and General entries require no CI-word remapping.
        }
    }
    let CiChunks {
        chunks: ci_chunks,
        word_chunk: ci_word_chunk,
    } = screening::build_ci_chunks(&compactor.kept_ci_words)?;
    Ok(RegexScreen::Patterns {
        entries: entries.into_boxed_slice(),
        ci_chunks,
        ci_word_chunk,
        ci_word_count: Count(compactor.kept_ci_words.len()),
    })
}

/// Returns whether a named capture group is one of the recognized directive action groups.
fn is_directive_action_group(name: CompilerStr<'_>) -> Flag {
    if matches!(
        name.0,
        GROUP_SAME
            | GROUP_NEXT
            | GROUP_PREV
            | GROUP_LINES
            | GROUP_FILE
            | GROUP_FILE_ANY
            | GROUP_DISABLE
            | GROUP_DISABLE_SPAN
            | GROUP_DISABLE_FLAT
            | GROUP_ENABLE
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Iteratively proves via regex HIR analysis that EVERY accepting branch of `root` captures an action group.
fn hir_always_captures_action(root: &Hir) -> Flag {
    let mut stack: Vec<ActionCont<'_>> = Vec::with_capacity(8);
    let mut current = ActionWork::Eval(root);
    loop {
        match current {
            ActionWork::Eval(hir) => match hir.kind() {
                HirKind::Capture(cap) => {
                    if cap.name.as_deref().is_some_and(|name| {
                        is_directive_action_group(CompilerStr(name)) == Flag::Raised
                    }) {
                        current = ActionWork::Return(Flag::Raised);
                    } else {
                        current = ActionWork::Eval(&cap.sub);
                    }
                }
                HirKind::Concat(subs) => {
                    if let Some((first, rest)) = subs.split_first() {
                        if !rest.is_empty() {
                            stack.push(ActionCont::Concat(rest));
                        }
                        current = ActionWork::Eval(first);
                    } else {
                        current = ActionWork::Return(Flag::Lowered);
                    }
                }
                HirKind::Alternation(subs) => {
                    if let Some((first, rest)) = subs.split_first() {
                        if !rest.is_empty() {
                            stack.push(ActionCont::Alt(rest));
                        }
                        current = ActionWork::Eval(first);
                    } else {
                        current = ActionWork::Return(Flag::Lowered);
                    }
                }
                HirKind::Repetition(rep) if rep.min >= 1 => {
                    current = ActionWork::Eval(&rep.sub);
                }
                HirKind::Empty
                | HirKind::Literal(_)
                | HirKind::Class(_)
                | HirKind::Look(_)
                | HirKind::Repetition(_) => {
                    current = ActionWork::Return(Flag::Lowered);
                }
            },
            ActionWork::Return(captured) => {
                let Some(cont) = stack.pop() else {
                    return captured;
                };
                match cont {
                    ActionCont::Concat(rest) => {
                        if captured == Flag::Raised {
                            current = ActionWork::Return(Flag::Raised);
                        } else if let Some((next, tail)) = rest.split_first() {
                            if !tail.is_empty() {
                                stack.push(ActionCont::Concat(tail));
                            }
                            current = ActionWork::Eval(next);
                        } else {
                            current = ActionWork::Return(Flag::Lowered);
                        }
                    }
                    ActionCont::Alt(rest) => {
                        if captured == Flag::Lowered {
                            current = ActionWork::Return(Flag::Lowered);
                        } else if let Some((next, tail)) = rest.split_first() {
                            if !tail.is_empty() {
                                stack.push(ActionCont::Alt(tail));
                            }
                            current = ActionWork::Eval(next);
                        } else {
                            current = ActionWork::Return(Flag::Raised);
                        }
                    }
                }
            }
        }
    }
}

/// Compiles the optional comment-directive grammar specification into active regex matchers.
pub(super) fn compile_comment_grammar(
    spec: CommentSpec,
) -> Result<CommentDirectiveGrammar, DirectCompileError> {
    match spec {
        CommentSpec::Defined {
            directive: dir_text,
            entry: entry_text,
        } => {
            let hir = match RegexParser::new().parse(&dir_text.0) {
                Ok(hir) => hir,
                Err(..) => return Err(DirectCompileError::InvalidRegex),
            };
            if hir_always_captures_action(&hir) == Flag::Lowered {
                return Err(DirectCompileError::InvalidRegex);
            }
            let directive = match search_build::build_byte_regex(UnboundedRegexPattern(&dir_text.0))
            {
                Ok(re) => re,
                Err(..) => return Err(DirectCompileError::InvalidRegex),
            };
            let entry = match search_build::build_byte_regex(UnboundedRegexPattern(&entry_text.0)) {
                Ok(re) => re,
                Err(..) => return Err(DirectCompileError::InvalidRegex),
            };
            let find_group = |re: &CompiledByteRegex, wanted: CompilerStr<'_>| {
                re.0.capture_names()
                    .enumerate()
                    .find_map(|(idx, name)| (name == Some(wanted.0)).then_some(Count(idx)))
                    .map_or(CaptureGroupSlot::Absent, CaptureGroupSlot::Group)
            };
            let groups = DirectiveGroups {
                list: find_group(&directive, CompilerStr(GROUP_LIST)),
                name: find_group(&entry, CompilerStr(GROUP_NAME)),
                audit: find_group(&entry, CompilerStr(GROUP_AUDIT)),
                same: find_group(&directive, CompilerStr(GROUP_SAME)),
                next: find_group(&directive, CompilerStr(GROUP_NEXT)),
                prev: find_group(&directive, CompilerStr(GROUP_PREV)),
                lines: find_group(&directive, CompilerStr(GROUP_LINES)),
                file: find_group(&directive, CompilerStr(GROUP_FILE)),
                file_any: find_group(&directive, CompilerStr(GROUP_FILE_ANY)),
                disable: find_group(&directive, CompilerStr(GROUP_DISABLE)),
                disable_span: find_group(&directive, CompilerStr(GROUP_DISABLE_SPAN)),
                disable_flat: find_group(&directive, CompilerStr(GROUP_DISABLE_FLAT)),
                enable: find_group(&directive, CompilerStr(GROUP_ENABLE)),
                span: find_group(&directive, CompilerStr(GROUP_SPAN)),
            };
            Ok(CommentDirectiveGrammar::Active(Box::new(
                ActiveCommentGrammar {
                    directive,
                    entry,
                    groups,
                },
            )))
        }
        CommentSpec::Absent => Ok(CommentDirectiveGrammar::Unused),
    }
}
