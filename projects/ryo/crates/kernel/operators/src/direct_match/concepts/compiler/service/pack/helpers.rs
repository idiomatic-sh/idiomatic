//! Screen pruning, regex-screen compaction, and comment-directive grammar compilation.

use super::super::super::constants::{
    BACKSLASH_BYTES, GROUP_AUDIT, GROUP_DISABLE, GROUP_DISABLE_FLAT, GROUP_DISABLE_SPAN,
    GROUP_ENABLE, GROUP_FILE, GROUP_FILE_ANY, GROUP_LINES, GROUP_LIST, GROUP_NAME, GROUP_NEXT,
    GROUP_PREV, GROUP_SAME, GROUP_SPAN,
};
use super::super::super::types::local::{PruneOutcome, PruneStats};
use super::super::super::types::{
    BuiltTries, ByteBox, CommentSpec, CompilerStr, DraftClause, ScreenRemap,
};
use super::super::{profile, screening};
use crate::direct_match::concepts::vm_ir::search::{CompiledByteRegex, NamedGroupLookup};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    ActiveCommentGrammar, CaptureGroupSlot, CommentDirectiveGrammar, CompiledShape,
    DirectiveGroups, RegexScreen, RegexScreenEntry, ScreenId,
};
use crate::direct_match::schema::{ClauseId, CompiledClause};
use regex_syntax::hir::{Hir, HirKind};
use rustc_hash::FxHashSet;
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, EdgePath, MatchElement, Navigation};
use ryo_relations::description::types::EscapeIntroducers;
use ryo_table::table::types::Count;
use std::mem;

/// Returns whether a root shape has a tight source-text or identifier-name filter.
fn has_selective_root_filter(root: &CompiledShape) -> Flag {
    let has_src = root.source_one_of.len() == 1
        && root
            .source_one_of
            .first()
            .is_some_and(|first| !first.is_empty() && first.len() <= 16);
    let has_name_fact = root.fact_tests.iter().any(|ft| {
        matches!(
            ft.property,
            SyntaxProperty::StaticName
                | SyntaxProperty::QualifiedName
                | SyntaxProperty::BindingTarget
        ) && matches!(ft.operator, Comparison::Equal | Comparison::In)
    });
    if has_src || has_name_fact {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns whether a root shape has an expensive navigation edge (semantic, descendant, ancestor,
/// nearest, non-direct path, or parent with nested probes).
fn has_expensive_root_edge(root: &CompiledShape) -> Flag {
    if root.edges.iter().any(|edge| {
        matches!(
            edge.navigation,
            Navigation::Declaration
                | Navigation::Shadowed
                | Navigation::Descendant
                | Navigation::Ancestor
                | Navigation::Nearest
        ) || (edge.navigation == Navigation::Parent && !edge.target.edges.is_empty())
            || !matches!(edge.through, EdgePath::Direct)
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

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

/// Whether every dispatch-trie path for a clause already indexes root text or operator spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextIndexCoverage {
    /// All paths index root text/op in the dispatch trie.
    Full,
    /// At least one path reaches the clause without text/op trie indexing.
    Partial,
}

/// Whether screening this clause's root syntax kind can skip the whole kind bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KindScreenCoverage {
    /// Every clause in at least one of this clause's root kinds carries a literal screen.
    WholeKind,
    /// Unscreened clauses share every root kind of this clause.
    Partial,
}

/// Pack-wide CFG and token requirements forced by unscreened clauses.
struct UnscreenedPackNeeds {
    /// Raised if any unscreened clause requires control-flow graph construction.
    cfg: Flag,
    /// Raised if any unscreened clause requires token stream materialization.
    tokens: Flag,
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

/// Stateful pruner dropping redundant pre-parse screens for packs containing unscreened clauses.
struct UnscreenedPackPruner<'a> {
    /// Syntax kinds where every clause carries a literal screen.
    screened_kinds: FxHashSet<KindBits>,
    /// Pack-wide CFG and token needs forced by unscreened clauses.
    pack_needs: UnscreenedPackNeeds,
    /// Raw interned literal needles.
    needles: &'a [ByteBox],
    /// Provider escape introducers for unscreened-pack literal selectivity checks.
    introducers: EscapeIntroducers,
    /// Whole-file regex screen entries.
    regex_entries: &'a [RegexScreenEntry],
    /// Clause indices where lazy literal recovery was applied.
    lazy_recovered: FxHashSet<usize>,
    /// Exact pruning counts accumulated across drafts.
    stats: PruneStats,
}

impl UnscreenedPackPruner<'_> {
    /// Prunes redundant literal screens for a single draft clause.
    fn prune_draft_literals(
        &mut self,
        idx: usize,
        draft: &mut DraftClause,
        text_coverage: TextIndexCoverage,
        kind_coverage: KindScreenCoverage,
        keeps_heavy_fact_screen: Flag,
    ) {
        let clause = &mut draft.clause;
        if !(draft.root.element == MatchElement::Node
            && text_coverage == TextIndexCoverage::Full
            && kind_coverage == KindScreenCoverage::Partial
            && keeps_heavy_fact_screen == Flag::Lowered
            && (clause.needs_cfg == Flag::Lowered || self.pack_needs.cfg == Flag::Raised)
            && (clause.needs_tokens == Flag::Lowered || self.pack_needs.tokens == Flag::Raised))
        {
            return;
        }
        let before_lit = clause.literal_groups.len();
        if before_lit == 0 {
            return;
        }
        if has_selective_root_filter(&draft.root) == Flag::Lowered
            && has_expensive_root_edge(&draft.root) == Flag::Raised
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
                self.lazy_recovered.extend([idx]);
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
        keeps_heavy_fact_screen: Flag,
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
            screening::is_group_allowed_unscreened(group, self.needles, self.introducers)
                == Flag::Raised
        });
        if tight_first_byte || text_coverage == TextIndexCoverage::Full || has_strong_literal {
            clause.regex_ids = Box::new([]);
        } else {
            let drop_ci = kind_coverage == KindScreenCoverage::Partial
                && has_expensive_root_edge(&draft.root) == Flag::Lowered
                && keeps_heavy_fact_screen == Flag::Lowered;
            let drop_general = kind_coverage == KindScreenCoverage::Partial
                && keeps_heavy_fact_screen == Flag::Lowered;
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
        idx: usize,
        draft: &mut DraftClause,
        text_coverage: TextIndexCoverage,
    ) {
        let kind_coverage = draft_kind_screen_coverage(&draft.root, &self.screened_kinds);
        let keeps_heavy_fact_screen = if draft.root.element == MatchElement::Node
            && draft
                .root
                .fact_tests
                .iter()
                .chain(
                    draft
                        .root
                        .edges
                        .iter()
                        .flat_map(|edge| edge.target.fact_tests.iter()),
                )
                .any(|ft| {
                    matches!(
                        ft.property,
                        SyntaxProperty::BindingTarget
                            | SyntaxProperty::PatternStatus
                            | SyntaxProperty::PatternIssue
                            | SyntaxProperty::PatternClass
                            | SyntaxProperty::PatternCharacter
                            | SyntaxProperty::PatternReference
                            | SyntaxProperty::PatternSequence
                    ) || (ft.property == SyntaxProperty::StringDecoded
                        && ft.operator == Comparison::Matches)
                }) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.prune_draft_literals(
            idx,
            draft,
            text_coverage,
            kind_coverage,
            keeps_heavy_fact_screen,
        );
        self.prune_draft_regexes(draft, text_coverage, kind_coverage, keeps_heavy_fact_screen);
    }
}

/// Drops redundant pre-parse screens when unscreened clauses already force full parsing.
pub(super) fn prune_screens_for_unscreened_pack(
    drafts: &mut [DraftClause],
    by_kind: &[Vec<ClauseId>],
    built: &BuiltTries,
    needles: &[ByteBox],
    introducers: EscapeIntroducers,
    regex_entries: &[RegexScreenEntry],
) -> PruneOutcome {
    let mut screened_kinds: FxHashSet<KindBits> = FxHashSet::default();
    for (kidx, bucket) in by_kind.iter().enumerate() {
        if bucket_all_screened(bucket, drafts) == Flag::Raised
            && let Ok(code) = u16::try_from(kidx)
        {
            screened_kinds.extend([KindBits(code)]);
        }
    }
    let unscreened_needs_cfg = if drafts.iter().any(|draft| {
        let clause = &draft.clause;
        clause.literal_groups.is_empty()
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
        clause.literal_groups.is_empty()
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
        lazy_recovered: FxHashSet::default(),
        stats: profile::empty_prune_stats(),
    };
    for (idx, (draft, &is_text)) in drafts
        .iter_mut()
        .zip(built.fully_text_indexed.iter())
        .enumerate()
    {
        let text_coverage = match is_text {
            Flag::Raised => TextIndexCoverage::Full,
            Flag::Lowered => TextIndexCoverage::Partial,
        };
        pruner.prune_draft(idx, draft, text_coverage);
    }
    PruneOutcome {
        lazy_recovered: pruner.lazy_recovered,
        stats: pruner.stats,
    }
}

/// Stateful compactor remapping live case-insensitive screening word IDs into a dense table.
struct CiWordCompactor {
    /// Uncompacted case-insensitive words consumed as live IDs are remapped.
    raw_ci_words: Vec<ByteBox>,
    /// Remap table from raw CI word ordinal to compacted ordinal.
    ci_remap: Vec<ScreenRemap>,
    /// Compacted live case-insensitive words.
    kept_ci_words: Vec<ByteBox>,
}

impl CiWordCompactor {
    /// Creates a compactor owning `raw_ci_words`.
    fn new(raw_ci_words: Vec<ByteBox>) -> Self {
        let count = raw_ci_words.len();
        Self {
            raw_ci_words,
            ci_remap: vec![ScreenRemap::Unmapped; count],
            kept_ci_words: Vec::with_capacity(count),
        }
    }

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
    let mut compactor = CiWordCompactor::new(raw_ci_words);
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
    let screening::CiChunks {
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
fn is_directive_action_group(name: &str) -> Flag {
    if matches!(
        name,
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

/// Continuation frame for iterative `hir_always_captures_action`.
enum ActionCont<'a> {
    /// Short-circuit OR over remaining concatenation siblings.
    Concat(&'a [Hir]),
    /// Short-circuit AND over remaining alternation branches.
    Alt(&'a [Hir]),
}

/// Current transition step for iterative `hir_always_captures_action`.
enum ActionWork<'a> {
    /// Evaluate HIR node `hir`.
    Eval(&'a Hir),
    /// Return action-capture verdict to the top continuation.
    Return(Flag),
}

/// Iteratively proves via regex HIR analysis that EVERY accepting branch of `root` captures an action group.
fn hir_always_captures_action(root: &Hir) -> Flag {
    let mut stack: Vec<ActionCont<'_>> = Vec::with_capacity(8);
    let mut current = ActionWork::Eval(root);
    loop {
        match current {
            ActionWork::Eval(hir) => match hir.kind() {
                HirKind::Capture(cap) => {
                    if cap
                        .name
                        .as_deref()
                        .is_some_and(|name| is_directive_action_group(name) == Flag::Raised)
                    {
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
            let hir = regex_syntax::Parser::new()
                .parse(&dir_text.0)
                .ok()
                .ok_or(DirectCompileError::InvalidRegex)?;
            if hir_always_captures_action(&hir) == Flag::Lowered {
                return Err(DirectCompileError::InvalidRegex);
            }
            let directive = CompiledByteRegex::new(&dir_text.0)
                .ok()
                .ok_or(DirectCompileError::InvalidRegex)?;
            let entry = CompiledByteRegex::new(&entry_text.0)
                .ok()
                .ok_or(DirectCompileError::InvalidRegex)?;
            let find_group =
                |re: &CompiledByteRegex, wanted: CompilerStr<'_>| match re.named_group(wanted.0) {
                    NamedGroupLookup::Index(idx) => CaptureGroupSlot::Group(idx),
                    NamedGroupLookup::Absent => CaptureGroupSlot::Absent,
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
