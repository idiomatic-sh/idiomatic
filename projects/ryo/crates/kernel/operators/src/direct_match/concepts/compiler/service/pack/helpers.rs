//! Screen pruning, regex-screen compaction, and comment-directive grammar compilation.

use super::super::super::constants::{
    BACKSLASH_BYTES, GROUP_AUDIT, GROUP_DISABLE, GROUP_DISABLE_FLAT, GROUP_DISABLE_SPAN,
    GROUP_ENABLE, GROUP_FILE, GROUP_FILE_ANY, GROUP_LINES, GROUP_LIST, GROUP_NAME, GROUP_NEXT,
    GROUP_PREV, GROUP_SAME, GROUP_SPAN,
};
use super::super::super::types::{
    BuiltTries, ByteBox, CommentSpec, CompilerStr, DraftClause, ScreenRemap,
};
use super::super::screening;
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

/// Returns [`Flag::Raised`] if every screen needle referenced by `grp` is a single byte.
fn is_single_byte_group(grp: &[ScreenId], needles: &[ByteBox]) -> Flag {
    if grp
        .iter()
        .all(|id| needles.get(id.0).is_some_and(|raw| raw.0.len() == 1))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `bucket` is non-empty and every clause in `bucket` has a literal screen.
fn bucket_all_screened(bucket: &[ClauseId], drafts: &[DraftClause]) -> Flag {
    if !bucket.is_empty()
        && bucket.iter().all(|id| {
            drafts
                .get(id.0)
                .is_some_and(|draft| !draft.clause.literal_groups.is_empty())
        })
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Prunes literal and regex pre-parse screens for a single draft clause under an unscreened pack.
fn prune_single_draft_screens(
    draft: &mut DraftClause,
    text_coverage: TextIndexCoverage,
    kind_coverage: KindScreenCoverage,
    pack_needs: &UnscreenedPackNeeds,
    needles: &[ByteBox],
    regex_entries: &[RegexScreenEntry],
) -> Flag {
    let clause = &mut draft.clause;
    let keeps_heavy_fact_screen = draft.root.element == MatchElement::Node
        && draft
            .root
            .edges
            .iter()
            .flat_map(|edge| edge.target.fact_tests.iter())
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
                )
            });
    let mut recovered = Flag::Lowered;
    if draft.root.element == MatchElement::Node
        && text_coverage == TextIndexCoverage::Full
        && kind_coverage == KindScreenCoverage::Partial
        && !keeps_heavy_fact_screen
        && (clause.needs_cfg == Flag::Lowered || pack_needs.cfg == Flag::Raised)
        && (clause.needs_tokens == Flag::Lowered || pack_needs.tokens == Flag::Raised)
    {
        if has_selective_root_filter(&draft.root) == Flag::Lowered
            && has_expensive_root_edge(&draft.root) == Flag::Raised
            && !clause.literal_groups.is_empty()
        {
            let lazy_groups: Vec<Box<[ScreenId]>> = clause
                .literal_groups
                .iter()
                .filter(|group| is_high_selectivity_lazy_group(group, needles) == Flag::Raised)
                .cloned()
                .collect();
            if lazy_groups.is_empty() {
                clause.literal_groups = Box::new([]);
            } else {
                clause.literal_groups = lazy_groups.into_boxed_slice();
                recovered = Flag::Raised;
            }
        } else if !draft.root.edges.is_empty() && !clause.literal_groups.is_empty() {
            let mut groups = mem::replace(&mut clause.literal_groups, Box::new([])).into_vec();
            groups.retain(|grp| is_single_byte_group(grp, needles) == Flag::Raised);
            clause.literal_groups = groups.into_boxed_slice();
        } else {
            clause.literal_groups = Box::new([]);
        }
    }
    if !clause.regex_ids.is_empty()
        && draft.root.element == MatchElement::Node
        && (clause.needs_cfg == Flag::Lowered || pack_needs.cfg == Flag::Raised)
        && (clause.needs_tokens == Flag::Lowered || pack_needs.tokens == Flag::Raised)
    {
        let tight_first_byte =
            clause.first_byte[0].count_ones() + clause.first_byte[1].count_ones() <= 4;
        if tight_first_byte
            || text_coverage == TextIndexCoverage::Full
            || !clause.literal_groups.is_empty()
        {
            clause.regex_ids = Box::new([]);
        } else {
            let drop_ci = kind_coverage == KindScreenCoverage::Partial
                && has_expensive_root_edge(&draft.root) == Flag::Lowered;
            let drop_general = clause.needs_tokens == Flag::Lowered;
            let kept: Vec<ScreenId> = clause
                .regex_ids
                .iter()
                .copied()
                .filter(|id| {
                    (!drop_general
                        || !matches!(regex_entries.get(id.0), Some(RegexScreenEntry::General(_))))
                        && (!drop_ci
                            || !matches!(
                                regex_entries.get(id.0),
                                Some(RegexScreenEntry::CiAsciiEscape(_))
                            ))
                })
                .collect();
            clause.regex_ids = kept.into_boxed_slice();
        }
    }
    recovered
}

/// Drops redundant pre-parse screens when unscreened clauses already force full parsing.
pub(super) fn prune_screens_for_unscreened_pack(
    drafts: &mut [DraftClause],
    by_kind: &[Vec<ClauseId>],
    built: &BuiltTries,
    needles: &[ByteBox],
    regex_entries: &[RegexScreenEntry],
) -> FxHashSet<usize> {
    let mut lazy_recovered: FxHashSet<usize> = FxHashSet::default();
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
    let pack_needs = UnscreenedPackNeeds {
        cfg: unscreened_needs_cfg,
        tokens: unscreened_needs_tokens,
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
        let kind_coverage = draft_kind_screen_coverage(&draft.root, &screened_kinds);
        let recovered = prune_single_draft_screens(
            draft,
            text_coverage,
            kind_coverage,
            &pack_needs,
            needles,
            regex_entries,
        );
        if recovered == Flag::Raised {
            lazy_recovered.extend([idx]);
        }
    }
    lazy_recovered
}

/// Remaps case-insensitive screening word IDs in place, moving kept words out of `raw_ci_words`.
fn remap_ci_word_ids(
    ids: &mut [ScreenId],
    raw_ci_words: &mut [ByteBox],
    ci_remap: &mut [ScreenRemap],
    kept_ci_words: &mut Vec<ByteBox>,
) {
    for id in ids.iter_mut() {
        let Some(slot) = ci_remap.get_mut(id.0) else {
            continue;
        };
        if let ScreenRemap::Mapped(mapped) = *slot {
            *id = mapped;
        } else if let Some(raw_word) = raw_ci_words.get_mut(id.0) {
            let nid = ScreenId(kept_ci_words.len());
            kept_ci_words.push(ByteBox(mem::take(&mut raw_word.0)));
            *slot = ScreenRemap::Mapped(nid);
            *id = nid;
        } else {
            // Out-of-range word ID cannot occur for valid interned entries.
        }
    }
}

/// Compacts live case-insensitive words and builds the pack's `RegexScreen`.
pub(super) fn build_regex_screen(
    mut regex_entries: Vec<RegexScreenEntry>,
    mut raw_ci_words: Vec<ByteBox>,
    clauses: &[CompiledClause],
) -> Result<RegexScreen, DirectCompileError> {
    if regex_entries.is_empty() {
        return Ok(RegexScreen::Disabled);
    }
    let mut live_regex = vec![Flag::Lowered; regex_entries.len()];
    for &rid in clauses.iter().flat_map(|clause| clause.regex_ids.iter()) {
        if let Some(slot) = live_regex.get_mut(rid.0) {
            *slot = Flag::Raised;
        }
    }
    let mut kept_ci_words: Vec<ByteBox> = Vec::new();
    let mut ci_remap: Vec<ScreenRemap> = vec![ScreenRemap::Unmapped; raw_ci_words.len()];
    for (entry, &alive) in regex_entries.iter_mut().zip(&live_regex) {
        if alive == Flag::Lowered {
            continue;
        }
        let ids = match entry {
            RegexScreenEntry::CiAscii(ids) | RegexScreenEntry::CiAsciiEscape(ids) => ids,
            RegexScreenEntry::General(_)
            | RegexScreenEntry::AnyByte { .. }
            | RegexScreenEntry::MinLineLen(_)
            | RegexScreenEntry::CharClass { .. }
            | RegexScreenEntry::NonPrintable { .. } => continue,
        };
        remap_ci_word_ids(ids, &mut raw_ci_words, &mut ci_remap, &mut kept_ci_words);
    }
    let screening::CiChunks {
        chunks: ci_chunks,
        word_chunk: ci_word_chunk,
    } = screening::build_ci_chunks(&kept_ci_words)?;
    Ok(RegexScreen::Patterns {
        entries: regex_entries.into_boxed_slice(),
        ci_chunks,
        ci_word_chunk,
        ci_word_count: Count(kept_ci_words.len()),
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
    let mut stack: Vec<ActionCont<'_>> = Vec::new();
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
