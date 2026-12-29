//! Shared `ScopedGuards`, `FactRegex`, `TextRegex`, and `ChildFactScan` trie split builders.

use super::super::super::constants::{
    MAX_TRIE_ARENA_NODES, USED_CHILD_SCAN_ABSENT, USED_CHILD_SCAN_EXISTS, USED_FACT_REGEX_EXCLUDE,
    USED_FACT_REGEX_MATCH, USED_TEXT_REGEX_EXCLUDE, USED_TEXT_REGEX_MATCH,
};
use super::super::super::types::{
    BuildCtx, Entry, TrieAscent, TrieBuildState, TrieChoice, TrieMask,
};
use super::super::dag_ir::DagAtom;
use super::super::trie_select;
use super::drain::{
    ActiveShapeIr, AtomBitLookup, ChildScanFactKey, RegexKey, active_shape_ir, child_scan_fact_key,
    consume_atom, find_atom_bit,
};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, KindFilter};
use crate::direct_match::concepts::vm_ir::trie::{
    ChildFactScanData, ChildScanFact, FactRegexSplit, ScopedGuardsSplit, SplitKey, TextRegexSplit,
    TrieNode,
};
use crate::direct_match::schema::ClauseScopedGuards;
use rustc_hash::FxHashMap;
use ryo_language::{Flag, SyntaxProperty};

/// Admission mode for [`build_scoped_guards_split`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum ScopedGuardSplitMode {
    /// Only split when every entry shares the exact same guard mask (zero wildcard stack push).
    UniformOnly,
    /// Split on the most frequent guard mask, routing remaining entries to wildcard.
    Any,
}

/// Attempts to build a root-depth `SplitKey::ScopedGuards` partition on the most common unconsumed guard mask.
pub(in super::super) fn build_scoped_guards_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    mode: ScopedGuardSplitMode,
) -> TrieChoice {
    if ctx.depth.0 != 0 || state.arena.len() >= MAX_TRIE_ARENA_NODES {
        return TrieChoice::Unbuilt;
    }
    let mut counts: FxHashMap<ClauseScopedGuards, usize> = FxHashMap::default();
    for entry in entries {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(entry)
            && let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if matches!(atom, DagAtom::ScopedGuards(_)) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            })
            && let Some(DagAtom::ScopedGuards(guards)) = shape_ir.atoms.get(bit)
        {
            *counts.entry(*guards).or_insert(0) += 1;
        }
    }
    let Some((best_guards, best_count)) = counts
        .into_iter()
        .max_by(|(lg, lc), (rg, rc)| lc.cmp(rc).then_with(|| rg.cmp(lg)))
    else {
        return TrieChoice::Unbuilt;
    };
    if mode == ScopedGuardSplitMode::UniformOnly && best_count != entries.len() {
        return TrieChoice::Unbuilt;
    }
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(&entry)
            && let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if matches!(atom, DagAtom::ScopedGuards(guards) if *guards == best_guards) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            })
        {
            matched.push(consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    let next = state.build_node(&matched, ctx);
    let wild_id = state.build_node(&wildcard, ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::ScopedGuards(Box::new(ScopedGuardsSplit {
                req: best_guards.req,
                forbid: best_guards.forbid,
                next,
            })),
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Attempts to build a shared `SplitKey::FactRegex` split for `expect_match` (`Matches` or `Excludes`).
pub(in super::super) fn build_fact_regex_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    expect_match: Flag,
) -> TrieChoice {
    let used_bit = if expect_match == Flag::Raised {
        USED_FACT_REGEX_MATCH
    } else {
        USED_FACT_REGEX_EXCLUDE
    };
    if (ctx.used_mask.0 & used_bit) != 0 || state.arena.len() >= MAX_TRIE_ARENA_NODES {
        return TrieChoice::Unbuilt;
    }
    let mut counts: FxHashMap<(SyntaxProperty, RegexKey), (usize, &CompiledRegex)> =
        FxHashMap::default();
    for entry in entries {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(entry)
            && let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if matches!(atom, DagAtom::FactRegex { expect_match: em, .. } if *em == expect_match)
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            })
            && let Some(DagAtom::FactRegex {
                property, regex, ..
            }) = shape_ir.atoms.get(bit)
        {
            counts
                .entry((*property, RegexKey::from_compiled(regex)))
                .or_insert((0, regex))
                .0 += 1;
        }
    }
    let Some(((best_prop, best_pattern), (_, best_regex))) = counts
        .into_iter()
        .max_by(|(lk, (lc, _)), (rk, (rc, _))| lc.cmp(rc).then_with(|| rk.cmp(lk)))
    else {
        return TrieChoice::Unbuilt;
    };
    let best_regex = best_regex.clone();
    let best_key = (best_prop, best_pattern);
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(&entry)
            && let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if let DagAtom::FactRegex {
                    property,
                    regex,
                    expect_match: em,
                } = atom
                    && *em == expect_match
                    && *property == best_key.0
                    && RegexKey::from_compiled(regex) == best_key.1
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            })
        {
            matched.push(consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let next = state.build_node(&matched, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::FactRegex(Box::new(FactRegexSplit {
                property: best_prop,
                regex: best_regex,
                expect_match,
                next,
            })),
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Extract the first unconsumed source-text regex/prefix atom matching `expect_match`.
enum TextRegexAtom {
    /// No matching source-text regex/prefix atom.
    Absent,
    /// Matched `SourcePrefix` or `SourceRegex`.
    Found {
        /// Canonical deduplication key.
        key: RegexKey,
        /// Owned compiled regex.
        regex: CompiledRegex,
    },
}

/// Extract the first matching source-text regex/prefix atom from `shape_ir`.
fn find_text_regex_atom(
    shape_ir: &super::super::dag_ir::ShapeIr,
    atoms_rem: u64,
    expect_match: Flag,
) -> TextRegexAtom {
    let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, atoms_rem, |atom| {
        let hit = match atom {
            DagAtom::SourcePrefix { positive, .. } => *positive == expect_match,
            DagAtom::SourceRegex {
                expect_match: em, ..
            } => *em == expect_match,
            DagAtom::ScopedGuards(_)
            | DagAtom::Tag(_)
            | DagAtom::OpExact(_)
            | DagAtom::SourceExact(_)
            | DagAtom::SourceNotIn(_)
            | DagAtom::FactExact { .. }
            | DagAtom::FactZero(_)
            | DagAtom::FactNotIn { .. }
            | DagAtom::FactRegex { .. }
            | DagAtom::ClosedChildScan { .. }
            | DagAtom::ParentKindOnly(_)
            | DagAtom::AbsentField(_) => false,
        };
        if hit { Flag::Raised } else { Flag::Lowered }
    }) else {
        return TextRegexAtom::Absent;
    };
    match shape_ir.atoms.get(bit) {
        Some(DagAtom::SourcePrefix { prefix, .. }) => TextRegexAtom::Found {
            key: RegexKey::StartsWith(prefix.clone()),
            regex: CompiledRegex::StartsWith(prefix.clone()),
        },
        Some(DagAtom::SourceRegex { regex, .. }) => TextRegexAtom::Found {
            key: RegexKey::from_compiled(regex),
            regex: regex.clone(),
        },
        Some(
            DagAtom::ScopedGuards(_)
            | DagAtom::Tag(_)
            | DagAtom::OpExact(_)
            | DagAtom::SourceExact(_)
            | DagAtom::SourceNotIn(_)
            | DagAtom::FactExact { .. }
            | DagAtom::FactZero(_)
            | DagAtom::FactNotIn { .. }
            | DagAtom::FactRegex { .. }
            | DagAtom::ClosedChildScan { .. }
            | DagAtom::ParentKindOnly(_)
            | DagAtom::AbsentField(_),
        )
        | None => TextRegexAtom::Absent,
    }
}

/// Attempts to build a shared `SplitKey::TextRegex` split for `expect_match` (`matches` or `excludes`).
pub(in super::super) fn build_text_regex_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    expect_match: Flag,
) -> TrieChoice {
    let used_bit = if expect_match == Flag::Raised {
        USED_TEXT_REGEX_MATCH
    } else {
        USED_TEXT_REGEX_EXCLUDE
    };
    if (ctx.used_mask.0 & used_bit) != 0 || state.arena.len() >= MAX_TRIE_ARENA_NODES {
        return TrieChoice::Unbuilt;
    }
    let mut counts: FxHashMap<RegexKey, (usize, CompiledRegex)> = FxHashMap::default();
    for entry in entries {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(entry)
            && let TextRegexAtom::Found { key, regex, .. } =
                find_text_regex_atom(shape_ir, entry.atoms_rem, expect_match)
        {
            counts.entry(key).or_insert((0, regex)).0 += 1;
        }
    }
    let Some((best_key, (_, best_regex))) = counts
        .into_iter()
        .max_by(|(lk, (lc, _)), (rk, (rc, _))| lc.cmp(rc).then_with(|| rk.cmp(lk)))
    else {
        return TrieChoice::Unbuilt;
    };
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(&entry)
            && let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                let hit = match atom {
                    DagAtom::SourcePrefix { prefix, positive } => {
                        *positive == expect_match
                            && RegexKey::StartsWith(prefix.clone()) == best_key
                    }
                    DagAtom::SourceRegex {
                        regex,
                        expect_match: em,
                    } => *em == expect_match && RegexKey::from_compiled(regex) == best_key,
                    DagAtom::ScopedGuards(_)
                    | DagAtom::Tag(_)
                    | DagAtom::OpExact(_)
                    | DagAtom::SourceExact(_)
                    | DagAtom::SourceNotIn(_)
                    | DagAtom::FactExact { .. }
                    | DagAtom::FactZero(_)
                    | DagAtom::FactNotIn { .. }
                    | DagAtom::FactRegex { .. }
                    | DagAtom::ClosedChildScan { .. }
                    | DagAtom::ParentKindOnly(_)
                    | DagAtom::AbsentField(_) => false,
                };
                if hit { Flag::Raised } else { Flag::Lowered }
            })
        {
            matched.push(consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let next = state.build_node(&matched, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::TextRegex(Box::new(TextRegexSplit {
                regex: best_regex,
                expect_match,
                next,
            })),
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Canonical deduplication key for shared `ChildFactScan` splits.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct ChildScanKey {
    /// Sorted deduplicated target syntax kinds.
    kinds: Box<[u16]>,
    /// Canonical optional fact predicate key.
    fact: ChildScanFactKey,
}

/// Build a canonical [`ChildScanKey`] from a [`DagAtom::ClosedChildScan`].
fn closed_child_key(raw_kinds: &[ryo_language::KindBits], fact: &ChildScanFact) -> ChildScanKey {
    let mut kinds: Vec<u16> = raw_kinds.iter().map(|&kind| u16::from(kind)).collect();
    kinds.sort_unstable();
    kinds.dedup();
    ChildScanKey {
        kinds: kinds.into_boxed_slice(),
        fact: child_scan_fact_key(fact),
    }
}

/// Attempts to build a shared `TrieNode::ChildFactScan` split strictly at `TrieAscent::AtOrBelowRoot`.
pub(in super::super) fn build_child_fact_scan_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    expect_exists: Flag,
) -> TrieChoice {
    let used_bit = if expect_exists == Flag::Raised {
        USED_CHILD_SCAN_EXISTS
    } else {
        USED_CHILD_SCAN_ABSENT
    };
    if ctx.ascent == TrieAscent::AscendedParent
        || (ctx.used_mask.0 & used_bit) != 0
        || state.arena.len() >= MAX_TRIE_ARENA_NODES
    {
        return TrieChoice::Unbuilt;
    }
    let mut counts: FxHashMap<ChildScanKey, (usize, &KindFilter, &ChildScanFact)> =
        FxHashMap::default();
    let mut seen_entry_keys: Vec<ChildScanKey> = Vec::new();
    for entry in entries {
        seen_entry_keys.clear();
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(entry) {
            let mut rem = entry.atoms_rem;
            while rem != 0 {
                let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                    break;
                };
                rem &= rem - 1;
                if let Some(DagAtom::ClosedChildScan {
                    kinds,
                    fact,
                    expect_exists: ex,
                    raw_kinds,
                }) = shape_ir.atoms.get(bit)
                    && *ex == expect_exists
                {
                    let key = closed_child_key(raw_kinds, fact);
                    if !seen_entry_keys.contains(&key) {
                        seen_entry_keys.push(key.clone());
                        counts.entry(key).or_insert((0, kinds, fact)).0 += 1;
                    }
                }
            }
        }
    }
    let Some((best_key, (_, best_kinds, best_fact))) = counts
        .into_iter()
        .max_by(|(lk, (lc, ..)), (rk, (rc, ..))| lc.cmp(rc).then_with(|| rk.cmp(lk)))
    else {
        return TrieChoice::Unbuilt;
    };
    let best_kinds = best_kinds.clone();
    let best_fact = best_fact.clone();
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(&entry)
            && let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if let DagAtom::ClosedChildScan {
                    fact,
                    expect_exists: ex,
                    raw_kinds,
                    ..
                } = atom
                    && *ex == expect_exists
                    && closed_child_key(raw_kinds, fact) == best_key
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            })
        {
            matched.push(consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let next = state.build_node(&matched, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::ChildFactScan(Box::new(ChildFactScanData {
            kinds: best_kinds,
            fact: best_fact,
            expect_exists,
            next,
            wildcard: wild_id,
        })),
        trie_select::live_set(entries),
    ))
}
