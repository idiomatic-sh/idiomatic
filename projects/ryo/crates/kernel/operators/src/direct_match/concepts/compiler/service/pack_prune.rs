//! Screen pruning, regex-screen compaction, and comment-directive grammar compilation.

use super::super::schema::{ActionCont, ActionWork};
use super::super::types::{DirPrefixBuf, DraftClause, PackPruneMut, PackRegexCache};
use super::{profile, search_build};
use crate::direct_match::concepts::compiler_screening::schema::{DirPrefix, DirPrefixKey};
use crate::direct_match::concepts::compiler_screening::types::{
    CommentSpec, ExpensiveRootEdges, PruneStats, RegexScreenSpec, ScreenRemap,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    GROUP_AUDIT, GROUP_DISABLE, GROUP_DISABLE_FLAT, GROUP_DISABLE_SPAN, GROUP_ENABLE, GROUP_FILE,
    GROUP_FILE_ANY, GROUP_LINES, GROUP_LIST, GROUP_NAME, GROUP_NEXT, GROUP_PREV, GROUP_SAME,
    GROUP_SPAN,
};
use crate::direct_match::concepts::compiler_shape::types::{CompilerStr, CompilerText};
use crate::direct_match::concepts::compiler_trie::schema::BuiltTries;
use crate::direct_match::concepts::program_ir::schema::{
    ActiveCommentGrammar, CaptureGroupSlot, CommentDirectiveGrammar, CompiledEdge, DirectiveGroups,
    DirectoryGate,
};
use crate::direct_match::concepts::screen_ir::schema::{RegexScreen, RegexScreenEntry, ScreenId};
use crate::direct_match::concepts::vm_search::schema::{CompiledByteRegex, UnboundedRegexPattern};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use regex_syntax::Parser as RegexParser;
use regex_syntax::hir::{Hir, HirKind, Look};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchElement, MatchExtent, MatchProperty, MatchValue, Navigation,
};
use ryo_relations::table::types::Count;
use std::str;

/// Compiles one `RegexScreenSpec` into a 2-variant `RegexScreenEntry`.
pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
    cache: &mut PackRegexCache,
) -> Result<RegexScreenEntry, DirectCompileError> {
    match spec {
        RegexScreenSpec::MinLineLen(min_len) => Ok(RegexScreenEntry::MinLineLen(*min_len)),
        RegexScreenSpec::Pattern { pattern, guard } => {
            let regex = cache.compile_raw(CompilerStr(pattern.0.as_ref()))?;
            Ok(RegexScreenEntry::ByteRegex {
                regex,
                guard: *guard,
            })
        }
    }
}

/// Returns whether every kind in `kinds` is marked unscreened in `unscreened_kinds`.
fn all_kinds_unscreened(kinds: &[KindBits], unscreened_kinds: KindMask) -> Flag {
    for &kind in kinds {
        if unscreened_kinds[kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns whether any root edge performs expensive ancestor, descendant, or semantic traversal.
fn has_expensive_root_edge(edges: &[CompiledEdge]) -> Flag {
    for edge in edges {
        if matches!(
            edge.navigation,
            Navigation::Parent
                | Navigation::Ancestor
                | Navigation::Descendant
                | Navigation::Nearest
                | Navigation::Declaration
                | Navigation::Shadowed
        ) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Captures per-draft expensive root-edge flags BEFORE `dag_ir::lower_drafts_to_ir` empties `draft.root`.
pub(super) fn compute_expensive_root_edges(drafts: &[DraftClause]) -> Box<[Flag]> {
    drafts
        .iter()
        .map(|draft| has_expensive_root_edge(&draft.root.edges))
        .collect()
}

/// Drops redundant pre-parse screens on AST clauses whose root kinds are already unscreened.
pub(super) fn prune_screens_for_unscreened_pack(
    drafts: &mut [DraftClause],
    built: &BuiltTries,
    expensive_root_edges: ExpensiveRootEdges<'_>,
) -> PruneStats {
    let mut stats = profile::empty_prune_stats();
    let mut unscreened_kinds = KindMask::EMPTY;
    let mut pack_needs_cfg = Flag::Lowered;
    let mut pack_needs_tokens = Flag::Lowered;
    let mut pack_needs_ancestors = Flag::Lowered;
    for draft in drafts.iter() {
        let cl = &draft.clause;
        let is_unscreened_emit = !matches!(
            cl.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) && cl.literal_groups.is_empty()
            && cl.regex_ids.is_empty()
            && cl.file_guards.is_empty()
            && cl.file_or_groups.is_empty();
        if !is_unscreened_emit {
            continue;
        }
        if draft.root.element == MatchElement::Node {
            unscreened_kinds.extend(draft.root.kinds.iter().copied());
        }
        if cl.needs_cfg == Flag::Raised {
            pack_needs_cfg = Flag::Raised;
        }
        if cl.needs_tokens == Flag::Raised {
            pack_needs_tokens = Flag::Raised;
        }
        if cl.needs_ancestors == Flag::Raised {
            pack_needs_ancestors = Flag::Raised;
        }
    }
    for ((draft, &text_indexed), &expensive_edge) in drafts
        .iter_mut()
        .zip(&built.fully_text_indexed)
        .zip(expensive_root_edges.0)
    {
        let cl = &mut draft.clause;
        if draft.root.element != MatchElement::Node
            || draft.root.kinds.is_empty()
            || all_kinds_unscreened(&draft.root.kinds, unscreened_kinds) == Flag::Lowered
            || (cl.needs_cfg == Flag::Raised && pack_needs_cfg == Flag::Lowered)
            || (cl.needs_tokens == Flag::Raised && pack_needs_tokens == Flag::Lowered)
            || (cl.needs_ancestors == Flag::Raised && pack_needs_ancestors == Flag::Lowered)
        {
            continue;
        }
        if text_indexed == Flag::Raised && !cl.literal_groups.is_empty() {
            stats.pruned_literal_clauses.0 += 1;
            stats.pruned_literal_groups.0 += cl.literal_groups.len();
            cl.literal_groups = Box::new([]);
        }
        if expensive_edge == Flag::Lowered && !cl.regex_ids.is_empty() {
            stats.pruned_regex_clauses.0 += 1;
            stats.pruned_regex_refs.0 += cl.regex_ids.len();
            cl.regex_ids = Box::new([]);
        }
    }
    stats
}

/// Compiles only surviving live regex screen specs densely and remaps `draft.clause.regex_ids` in place.
pub(super) fn compile_live_regex_screen(
    specs: &[RegexScreenSpec],
    mut_state: &mut PackPruneMut<'_>,
) -> Result<RegexScreen, DirectCompileError> {
    if specs.is_empty() {
        return Ok(RegexScreen::Disabled);
    }
    let mut remap = vec![ScreenRemap::Unmapped; specs.len()];
    let mut kept: Vec<RegexScreenEntry> = Vec::with_capacity(specs.len());
    for rid in mut_state
        .drafts
        .iter_mut()
        .flat_map(|draft| draft.clause.regex_ids.iter_mut())
    {
        let Some(slot) = remap.get_mut(rid.0) else {
            continue;
        };
        match *slot {
            ScreenRemap::Mapped(mapped) => *rid = mapped,
            ScreenRemap::Unmapped => {
                if let Some(spec) = specs.get(rid.0) {
                    let mapped = ScreenId(kept.len());
                    kept.push(compile_regex_screen_entry(spec, mut_state.regex_cache)?);
                    *slot = ScreenRemap::Mapped(mapped);
                    *rid = mapped;
                }
            }
        }
    }
    if kept.is_empty() {
        return Ok(RegexScreen::Disabled);
    }
    Ok(RegexScreen::Patterns(kept.into_boxed_slice()))
}

/// Extracts the slash-terminated directory prefix of `path`, if one exists.
fn slash_dir_prefix(path: CompilerStr<'_>) -> DirPrefix {
    match path.0.rfind('/').and_then(|pos| path.0.get(..=pos)) {
        Some(prefix) => DirPrefix::Prefix(CompilerText(prefix.into())),
        None => DirPrefix::Unrestricted,
    }
}

impl DirPrefixBuf {
    /// Extracts a leading anchored directory prefix from a file-path regex pattern into `self.0`.
    fn extract_regex_dir_prefix(&mut self, pat: CompilerStr<'_>) -> DirPrefix {
        const RETAIN_CAP: usize = 256;
        let Ok(parsed) = RegexParser::new().parse(pat.0) else {
            return DirPrefix::Unrestricted;
        };
        let HirKind::Concat(items) = parsed.into_kind() else {
            return DirPrefix::Unrestricted;
        };
        if !matches!(
            items.first().map(Hir::kind),
            Some(HirKind::Look(Look::Start))
        ) {
            return DirPrefix::Unrestricted;
        }
        self.0.clear();
        if self.0.capacity() > RETAIN_CAP {
            self.0.shrink_to(RETAIN_CAP);
        }
        for item in items.iter().skip(1) {
            if let HirKind::Literal(bytes) = item.kind() {
                self.0.extend_from_slice(&bytes.0);
            } else {
                break;
            }
        }
        match str::from_utf8(&self.0) {
            Ok(text) => slash_dir_prefix(CompilerStr(text)),
            Err(..) => DirPrefix::Unrestricted,
        }
    }

    /// Extracts a required directory prefix from a clause's file guards, if one is proven.
    fn extract_clause_dir_prefix(&mut self, clause: &CompiledClause) -> DirPrefix {
        for guard in &clause.file_guards {
            let MatchValue::Read(_, MatchProperty::File) = &guard.condition.left else {
                continue;
            };
            let found = match (guard.condition.comparison, &guard.condition.right) {
                (Comparison::Equal, MatchValue::Bytes(word)) => {
                    slash_dir_prefix(CompilerStr(word.as_ref()))
                }
                (Comparison::Glob, MatchValue::Bytes(glob)) => {
                    let text = glob.as_ref();
                    let prefix = match text.split(['*', '?', '{', '[']).next() {
                        Some(part) => part,
                        None => text,
                    };
                    slash_dir_prefix(CompilerStr(prefix))
                }
                (Comparison::Matches, MatchValue::Bytes(pat)) => {
                    self.extract_regex_dir_prefix(CompilerStr(pat.as_ref()))
                }
                _ => DirPrefix::Unrestricted,
            };
            if let DirPrefix::Prefix(_) = found {
                return found;
            }
        }
        DirPrefix::Unrestricted
    }
}

/// Computes the pack-wide directory gate from all emit clauses' file-path guards.
pub(super) fn compute_dir_gate(clauses: &[CompiledClause]) -> DirectoryGate {
    let mut seen: FxHashSet<DirPrefixKey> = FxHashSet::with_hasher(FxBuildHasher);
    let mut prefixes: Vec<Box<str>> = Vec::with_capacity(clauses.len());
    let mut lit = DirPrefixBuf(Vec::with_capacity(64));
    let mut emit_count = 0_usize;
    for clause in clauses {
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            continue;
        }
        emit_count += 1;
        let DirPrefix::Prefix(prefix) = lit.extract_clause_dir_prefix(clause) else {
            return DirectoryGate::AllDirectories;
        };
        let key = DirPrefixKey(Box::from(prefix.0.as_ref()));
        if !seen.contains(&key) {
            seen.extend([key]);
            prefixes.push(prefix.0);
        }
    }
    if emit_count == 0 {
        return DirectoryGate::AllDirectories;
    }
    DirectoryGate::Prefixes(prefixes.into_boxed_slice())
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
            let Ok(hir) = RegexParser::new().parse(&dir_text.0) else {
                return Err(DirectCompileError::InvalidRegex);
            };
            if hir_always_captures_action(&hir) == Flag::Lowered {
                return Err(DirectCompileError::InvalidRegex);
            }
            let Ok(directive) = search_build::build_byte_regex(UnboundedRegexPattern(&dir_text.0))
            else {
                return Err(DirectCompileError::InvalidRegex);
            };
            let Ok(entry) = search_build::build_byte_regex(UnboundedRegexPattern(&entry_text.0))
            else {
                return Err(DirectCompileError::InvalidRegex);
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
