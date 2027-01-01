//! Shared `ScopedGuards`, `FactRegex`, `TextRegex`, and `ChildFactScan` trie split planners.

use super::{trie_select, trie_splits_drain};
use crate::direct_match::concepts::compiler_dag_ir::schema::{DagAtom, ShapeIr};
use crate::direct_match::concepts::compiler_dag_ir::types::{AtomBitMask, AtomSlotIdx};
use crate::direct_match::concepts::compiler_shape::types::CompilerBytes;
use crate::direct_match::concepts::compiler_trie::constants::{
    MAX_TRIE_ARENA_NODES, SCRATCH_RETAIN_CAP, USED_CHILD_SCAN_ABSENT, USED_CHILD_SCAN_EXISTS,
    USED_FACT_REGEX_EXCLUDE, USED_FACT_REGEX_MATCH, USED_TEXT_REGEX_EXCLUDE, USED_TEXT_REGEX_MATCH,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    BinarySplitOp, ChildScanCount, ChildScanCounter, Entry, EntryShapeView, FactRegexCount,
    SplitBranch, SplitPlan, TextRegexAtom, TextRegexCount, TextRegexSource,
};
use crate::direct_match::concepts::compiler_trie::types::{
    AtomBitLookup, AtomQuery, BestScopedGuards, ChildScanKey, ChildScanSpec, FactRegexKey,
    KeyByteSlice, KeyKindSlice, OwnedBuildCtx, RegexKey, RegexSplitSpec, TrieAscent, TrieMask,
};
use crate::direct_match::concepts::program_ir::schema::ClauseScopedGuards;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::{Count, Flag};

/// Find the first unconsumed `FactRegex` atom matching `key` and `spec.expect_match`.
fn find_fact_regex_exact_bit(
    ir: &ShapeIr,
    atoms_rem: AtomBitMask,
    key: FactRegexKey<'_>,
    spec: RegexSplitSpec,
) -> AtomBitLookup {
    let mut rem = atoms_rem.0;
    while rem != 0 {
        let Ok(bit) = u8::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(DagAtom::FactRegex {
            property,
            regex,
            expect_match,
        }) = ir.atoms.get(usize::from(bit))
            && *expect_match == spec.expect_match
            && *property == key.property
            && trie_splits_drain::regex_key_from_compiled(regex) == key.pattern
        {
            return AtomBitLookup::Bit(AtomSlotIdx(bit));
        }
    }
    AtomBitLookup::Absent
}

/// Find the first unconsumed `SourcePrefix`/`SourceRegex` atom matching `key` and `spec.expect_match`.
fn find_text_regex_exact_bit(
    ir: &ShapeIr,
    atoms_rem: AtomBitMask,
    key: RegexKey<'_>,
    spec: RegexSplitSpec,
) -> AtomBitLookup {
    let mut rem = atoms_rem.0;
    while rem != 0 {
        let Ok(bit) = u8::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        let matched = match ir.atoms.get(usize::from(bit)) {
            Some(DagAtom::SourcePrefix { prefix, positive }) => {
                *positive == spec.expect_match
                    && RegexKey::StartsWith(KeyByteSlice(prefix.0.as_ref())) == key
            }
            Some(DagAtom::SourceRegex {
                regex,
                expect_match,
            }) => {
                *expect_match == spec.expect_match
                    && trie_splits_drain::regex_key_from_compiled(regex) == key
            }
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
            | None => false,
        };
        if matched {
            return AtomBitLookup::Bit(AtomSlotIdx(bit));
        }
    }
    AtomBitLookup::Absent
}

/// Find the first unconsumed `ClosedChildScan` atom matching `key` and `spec.expect_exists`.
fn find_child_scan_exact_bit(
    ir: &ShapeIr,
    atoms_rem: AtomBitMask,
    key: ChildScanKey<'_>,
    spec: ChildScanSpec,
) -> AtomBitLookup {
    let mut rem = atoms_rem.0;
    while rem != 0 {
        let Ok(bit) = u8::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(DagAtom::ClosedChildScan {
            fact,
            expect_exists,
            raw_kinds,
            ..
        }) = ir.atoms.get(usize::from(bit))
            && *expect_exists == spec.expect_exists
        {
            let cand = ChildScanKey {
                kinds: KeyKindSlice(raw_kinds.as_ref()),
                fact: trie_splits_drain::child_scan_fact_key(fact),
            };
            if cand == key {
                return AtomBitLookup::Bit(AtomSlotIdx(bit));
            }
        }
    }
    AtomBitLookup::Absent
}

/// Find the most frequent unconsumed `ScopedGuards` mask across `entries`.
fn find_best_scoped_guards(entries: &[Entry<'_>]) -> BestScopedGuards {
    let mut counts: FxHashMap<ClauseScopedGuards, Count> = FxHashMap::with_hasher(FxBuildHasher);
    for entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
            && let AtomBitLookup::Bit(bit) =
                trie_splits_drain::find_atom_bit(shape_ir, entry.atoms_rem, AtomQuery::ScopedGuards)
            && let Some(DagAtom::ScopedGuards(guards)) = shape_ir.atoms.get(usize::from(bit.0))
        {
            counts.entry(*guards).or_insert(Count(0)).0 += 1;
        }
    }
    match counts
        .into_iter()
        .max_by(|(lg, lc), (rg, rc)| lc.cmp(rc).then_with(|| rg.cmp(lg)))
    {
        Some((guards, count)) => BestScopedGuards::Found { guards, count },
        None => BestScopedGuards::Absent,
    }
}

/// Partition `entries` on `best_guards` into a `SplitPlan`.
fn build_scoped_guards_plan<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    best_guards: ClauseScopedGuards,
    matched_count: Count,
) -> SplitPlan<'a> {
    let mut matched = Vec::with_capacity(matched_count.0);
    let mut wildcard = Vec::with_capacity(entries.len().saturating_sub(matched_count.0));
    let query = AtomQuery::ScopedGuardsExact(best_guards);
    for &entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
            && let AtomBitLookup::Bit(bit) =
                trie_splits_drain::find_atom_bit(shape_ir, entry.atoms_rem, query)
        {
            matched.push(trie_splits_drain::consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::ScopedGuards(best_guards),
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx: ctx,
    }))
}

/// Plans a root-depth `ScopedGuards` split only when every entry shares the exact same guard mask.
pub(super) fn plan_uniform_scoped_guards_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    if ctx.depth.0 != 0 || arena_len.0 >= MAX_TRIE_ARENA_NODES {
        return SplitPlan::Leaf;
    }
    let BestScopedGuards::Found { guards, count } = find_best_scoped_guards(entries) else {
        return SplitPlan::Leaf;
    };
    if count.0 != entries.len() {
        return SplitPlan::Leaf;
    }
    build_scoped_guards_plan(entries, ctx, guards, count)
}

/// Plans a root-depth `ScopedGuards` split on the most frequent unconsumed guard mask.
pub(super) fn plan_any_scoped_guards_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    if ctx.depth.0 != 0 || arena_len.0 >= MAX_TRIE_ARENA_NODES {
        return SplitPlan::Leaf;
    }
    let BestScopedGuards::Found { guards, count } = find_best_scoped_guards(entries) else {
        return SplitPlan::Leaf;
    };
    build_scoped_guards_plan(entries, ctx, guards, count)
}

/// Shared planner for positive or negative `FactRegex` splits driven by `spec`.
fn plan_fact_regex_with_spec<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
    spec: RegexSplitSpec,
) -> SplitPlan<'a> {
    if (ctx.used_mask.0 & spec.used_bit.0) != 0 || arena_len.0 >= MAX_TRIE_ARENA_NODES {
        return SplitPlan::Leaf;
    }
    let mut counts: FxHashMap<FactRegexKey<'a>, FactRegexCount<'a>> =
        FxHashMap::with_hasher(FxBuildHasher);
    for entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
            && let AtomBitLookup::Bit(bit) =
                trie_splits_drain::find_atom_bit(shape_ir, entry.atoms_rem, spec.query)
            && let Some(DagAtom::FactRegex {
                property, regex, ..
            }) = shape_ir.atoms.get(usize::from(bit.0))
        {
            let key = FactRegexKey {
                property: *property,
                pattern: trie_splits_drain::regex_key_from_compiled(regex),
            };
            counts
                .entry(key)
                .or_insert(FactRegexCount {
                    count: Count(0),
                    regex,
                })
                .count
                .0 += 1;
        }
    }
    let Some((best_key, best_val)) = counts
        .into_iter()
        .max_by(|(lk, lv), (rk, rv)| lv.count.cmp(&rv.count).then_with(|| rk.cmp(lk)))
    else {
        return SplitPlan::Leaf;
    };
    let best_regex = best_val.regex.clone();
    let mut matched = Vec::with_capacity(best_val.count.0);
    let mut wildcard = Vec::with_capacity(entries.len().saturating_sub(best_val.count.0));
    for &entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
            && let AtomBitLookup::Bit(bit) =
                find_fact_regex_exact_bit(shape_ir, entry.atoms_rem, best_key, spec)
        {
            matched.push(trie_splits_drain::consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | spec.used_bit.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::FactRegex {
            property: best_key.property,
            regex: best_regex,
            expect_match: spec.expect_match,
        },
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx,
    }))
}

/// Plans a positive `FactRegex` (`Matches`) split.
pub(super) fn plan_fact_regex_match_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    plan_fact_regex_with_spec(
        entries,
        ctx,
        arena_len,
        RegexSplitSpec {
            query: AtomQuery::FactRegexMatch,
            used_bit: USED_FACT_REGEX_MATCH,
            expect_match: Flag::Raised,
        },
    )
}

/// Plans a negative `FactRegex` (`Excludes`) split.
pub(super) fn plan_fact_regex_exclude_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    plan_fact_regex_with_spec(
        entries,
        ctx,
        arena_len,
        RegexSplitSpec {
            query: AtomQuery::FactRegexExclude,
            used_bit: USED_FACT_REGEX_EXCLUDE,
            expect_match: Flag::Lowered,
        },
    )
}

/// Extract the first matching source-text regex/prefix atom from `shape_ir` without cloning.
fn find_text_regex_atom<'a>(
    shape_ir: &'a ShapeIr,
    atoms_rem: AtomBitMask,
    query: AtomQuery,
) -> TextRegexAtom<'a> {
    let AtomBitLookup::Bit(bit) = trie_splits_drain::find_atom_bit(shape_ir, atoms_rem, query)
    else {
        return TextRegexAtom::Absent;
    };
    match shape_ir.atoms.get(usize::from(bit.0)) {
        Some(DagAtom::SourcePrefix { prefix, .. }) => TextRegexAtom::Found {
            key: RegexKey::StartsWith(KeyByteSlice(prefix.0.as_ref())),
            source: TextRegexSource::Prefix(CompilerBytes(prefix.0.as_ref())),
        },
        Some(DagAtom::SourceRegex { regex, .. }) => TextRegexAtom::Found {
            key: trie_splits_drain::regex_key_from_compiled(regex),
            source: TextRegexSource::Regex(regex),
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

/// Shared planner for positive or negative `TextRegex` splits driven by `spec`.
fn plan_text_regex_with_spec<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
    spec: RegexSplitSpec,
) -> SplitPlan<'a> {
    if (ctx.used_mask.0 & spec.used_bit.0) != 0 || arena_len.0 >= MAX_TRIE_ARENA_NODES {
        return SplitPlan::Leaf;
    }
    let mut counts: FxHashMap<RegexKey<'a>, TextRegexCount<'a>> =
        FxHashMap::with_hasher(FxBuildHasher);
    for entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
            && let TextRegexAtom::Found { key, source } =
                find_text_regex_atom(shape_ir, entry.atoms_rem, spec.query)
        {
            counts
                .entry(key)
                .or_insert(TextRegexCount {
                    count: Count(0),
                    source,
                })
                .count
                .0 += 1;
        }
    }
    let Some((best_key, best_val)) = counts
        .into_iter()
        .max_by(|(lk, lv), (rk, rv)| lv.count.cmp(&rv.count).then_with(|| rk.cmp(lk)))
    else {
        return SplitPlan::Leaf;
    };
    let best_regex = match best_val.source {
        TextRegexSource::Prefix(prefix) => CompiledRegex::StartsWith(Box::<[u8]>::from(prefix.0)),
        TextRegexSource::Regex(regex) => regex.clone(),
    };
    let mut matched = Vec::with_capacity(best_val.count.0);
    let mut wildcard = Vec::with_capacity(entries.len().saturating_sub(best_val.count.0));
    for &entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
            && let AtomBitLookup::Bit(bit) =
                find_text_regex_exact_bit(shape_ir, entry.atoms_rem, best_key, spec)
        {
            matched.push(trie_splits_drain::consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | spec.used_bit.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::TextRegex {
            regex: best_regex,
            expect_match: spec.expect_match,
        },
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx,
    }))
}

/// Plans a positive `TextRegex` (`Matches`) split.
pub(super) fn plan_text_regex_match_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    plan_text_regex_with_spec(
        entries,
        ctx,
        arena_len,
        RegexSplitSpec {
            query: AtomQuery::TextRegexMatch,
            used_bit: USED_TEXT_REGEX_MATCH,
            expect_match: Flag::Raised,
        },
    )
}

/// Plans a negative `TextRegex` (`Excludes`) split.
pub(super) fn plan_text_regex_exclude_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    plan_text_regex_with_spec(
        entries,
        ctx,
        arena_len,
        RegexSplitSpec {
            query: AtomQuery::TextRegexExclude,
            used_bit: USED_TEXT_REGEX_EXCLUDE,
            expect_match: Flag::Lowered,
        },
    )
}

/// Counts distinct matching `ClosedChildScan` atoms on one `ShapeIr` into `counter`.
pub(super) fn count_entry_child_scans<'a>(
    counter: &mut ChildScanCounter<'a>,
    shape_ir: &'a ShapeIr,
    atoms_rem: AtomBitMask,
    spec: ChildScanSpec,
) {
    counter.seen.clear();
    if counter.seen.capacity() > SCRATCH_RETAIN_CAP {
        counter.seen.shrink_to(SCRATCH_RETAIN_CAP);
    }
    let mut rem = atoms_rem.0;
    while rem != 0 {
        let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(DagAtom::ClosedChildScan {
            kinds,
            fact,
            expect_exists,
            raw_kinds,
        }) = shape_ir.atoms.get(bit)
            && *expect_exists == spec.expect_exists
        {
            let key = ChildScanKey {
                kinds: KeyKindSlice(raw_kinds.as_ref()),
                fact: trie_splits_drain::child_scan_fact_key(fact),
            };
            if counter.seen.insert(key) {
                counter
                    .counts
                    .entry(key)
                    .or_insert(ChildScanCount {
                        count: Count(0),
                        kinds,
                        fact,
                    })
                    .count
                    .0 += 1;
            }
        }
    }
}

/// Shared planner for positive or negative `ChildFactScan` splits driven by `spec`.
fn plan_child_fact_scan_with_spec<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
    spec: ChildScanSpec,
) -> SplitPlan<'a> {
    if ctx.ascent == TrieAscent::AscendedParent
        || (ctx.used_mask.0 & spec.used_bit.0) != 0
        || arena_len.0 >= MAX_TRIE_ARENA_NODES
    {
        return SplitPlan::Leaf;
    }
    let mut counter = ChildScanCounter {
        counts: FxHashMap::with_hasher(FxBuildHasher),
        seen: FxHashSet::with_hasher(FxBuildHasher),
    };
    for entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
        {
            count_entry_child_scans(&mut counter, shape_ir, entry.atoms_rem, spec);
        }
    }
    let Some((best_key, best_val)) = counter
        .counts
        .into_iter()
        .max_by(|(lk, lv), (rk, rv)| lv.count.cmp(&rv.count).then_with(|| rk.cmp(lk)))
    else {
        return SplitPlan::Leaf;
    };
    let best_kinds = best_val.kinds.clone();
    let best_fact = best_val.fact.clone();
    let mut matched = Vec::with_capacity(best_val.count.0);
    let mut wildcard = Vec::with_capacity(entries.len().saturating_sub(best_val.count.0));
    for &entry in entries {
        if let EntryShapeView::Node {
            shape: shape_ir, ..
        } = entry.view
            && let AtomBitLookup::Bit(bit) =
                find_child_scan_exact_bit(shape_ir, entry.atoms_rem, best_key, spec)
        {
            matched.push(trie_splits_drain::consume_atom(entry, bit));
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | spec.used_bit.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::ChildFactScan {
            kinds: best_kinds,
            fact: best_fact,
            expect_exists: spec.expect_exists,
        },
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx,
    }))
}

/// Plans a positive `ChildFactScan` (`Exists`) split.
pub(super) fn plan_child_fact_scan_exists_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    plan_child_fact_scan_with_spec(
        entries,
        ctx,
        arena_len,
        ChildScanSpec {
            used_bit: USED_CHILD_SCAN_EXISTS,
            expect_exists: Flag::Raised,
        },
    )
}

/// Plans a negative `ChildFactScan` (`Absent`) split.
pub(super) fn plan_child_fact_scan_absent_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    plan_child_fact_scan_with_spec(
        entries,
        ctx,
        arena_len,
        ChildScanSpec {
            used_bit: USED_CHILD_SCAN_ABSENT,
            expect_exists: Flag::Lowered,
        },
    )
}
