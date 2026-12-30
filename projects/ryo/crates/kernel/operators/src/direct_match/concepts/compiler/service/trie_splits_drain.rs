//! Exhaustive `DagAtom` drain and shared single-IR leaf helpers for `DecisionDag` compilation.
//!
//! [`build_node_for_atom`] and [`dag_atom_eq`] match every variant of [`DagAtom`] with **zero wildcards**:
//! adding any new `DagAtom` forces a `rustc` compile error here until `DecisionDag` executes it.

use super::super::types::{KindLutPairs, RawClauseIds, TextTrieEntries};
use super::ir_builders;
use crate::direct_match::concepts::compiler_dag_ir::constants::{MAX_SHAPE_ATOMS, NO_IR_NODE};
use crate::direct_match::concepts::compiler_dag_ir::schema::{ClauseIr, DagAtom, ShapeIr};
use crate::direct_match::concepts::compiler_dag_ir::types::{AtomBitMask, AtomSlotIdx, IrNodeIdx};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, ClauseU16, KindCodeKey, WordSlice,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    ActiveShapeIr, BinarySplitOp, Entry, GroupedKindSpans, KindBucketsPlan, KindEntry, PickedAtom,
    SplitBranch, SplitPlan, TextBranchTarget,
};
use crate::direct_match::concepts::compiler_trie::types::{
    AtomBitLookup, AtomQuery, ChildScanFactKey, ComparisonCode, EntrySpan, FactConstKey,
    KeyAsciiMask, KeyByteSlice, KeyMinRep, KeyWordSlice, KindGroupSpan, NotInSplitKind,
    OwnedBuildCtx, RegexKey, SplitKind,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledRegex, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{
    ChildFactScanData, ChildScanFact, FactRegexSplit, KindLut, ScopedGuardsSplit, SplitKey,
    TextRegexSplit, TextTrie, TrieNode,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BINDING_ACCESS_COUNT, BINDING_STATE_COUNT, BindingAccess, BindingState, ParsedEnum,
};
use ryo_language::{Count, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::BindingTargetSource;

/// Resolve the active [`ActiveShapeIr`] view for `entry`.
#[inline]
pub(super) fn active_shape_ir<'a>(entry: &Entry<'a>) -> ActiveShapeIr<'a> {
    if entry.node_idx != NO_IR_NODE
        && let ClauseIr::Node(ir) = entry.ir
        && let Some(node_ir) = ir.nodes.get(usize::from(entry.node_idx.0))
    {
        ActiveShapeIr::Ir(node_ir)
    } else {
        ActiveShapeIr::Raw(entry.raw_shape)
    }
}

/// Return `entry` with `DagAtom` ordinal `bit` cleared from `atoms_rem` (and `root_atoms_rem` if at root).
#[inline]
pub(super) fn consume_atom(mut entry: Entry<'_>, bit: AtomSlotIdx) -> Entry<'_> {
    if usize::from(bit.0) < MAX_SHAPE_ATOMS {
        let mask = !(1_u64 << bit.0);
        entry.atoms_rem = AtomBitMask(entry.atoms_rem.0 & mask);
        if entry.node_idx == IrNodeIdx(0) {
            entry.root_atoms_rem = AtomBitMask(entry.root_atoms_rem.0 & mask);
        }
    }
    entry
}

/// Map a fact-backed `SplitKind` to its `SyntaxProperty`.
const fn split_kind_fact_prop(kind: SplitKind) -> SyntaxProperty {
    match kind {
        SplitKind::StaticName | SplitKind::Text | SplitKind::Op => SyntaxProperty::StaticName,
        SplitKind::QualifiedName => SyntaxProperty::QualifiedName,
        SplitKind::BindingState => SyntaxProperty::BindingState,
        SplitKind::BindingAccess => SyntaxProperty::BindingAccess,
        SplitKind::BindingKind => SyntaxProperty::BindingKind,
        SplitKind::BindingTarget => SyntaxProperty::BindingTarget,
    }
}

/// Match one `DagAtom` against a closed typed [`AtomQuery`].
fn atom_matches_query(atom: &DagAtom, query: AtomQuery) -> Flag {
    let matched = match query {
        AtomQuery::ScopedGuards => matches!(atom, DagAtom::ScopedGuards(_)),
        AtomQuery::ScopedGuardsExact(target) => {
            matches!(atom, DagAtom::ScopedGuards(guards) if *guards == target)
        }
        AtomQuery::Tag => matches!(atom, DagAtom::Tag(_)),
        AtomQuery::ExactSplit(SplitKind::Text) => matches!(atom, DagAtom::SourceExact(_)),
        AtomQuery::ExactSplit(SplitKind::Op) => matches!(atom, DagAtom::OpExact(_)),
        AtomQuery::ExactSplit(kind) => matches!(
            atom,
            DagAtom::FactExact { property, .. } if *property == split_kind_fact_prop(kind)
        ),
        AtomQuery::FactZero(prop) => matches!(atom, DagAtom::FactZero(found) if *found == prop),
        AtomQuery::NotIn(NotInSplitKind::Text) => matches!(atom, DagAtom::SourceNotIn(_)),
        AtomQuery::NotIn(NotInSplitKind::StaticName) => matches!(
            atom,
            DagAtom::FactNotIn {
                property: SyntaxProperty::StaticName,
                ..
            }
        ),
        AtomQuery::NotIn(NotInSplitKind::StringDecoded) => matches!(
            atom,
            DagAtom::FactNotIn {
                property: SyntaxProperty::StringDecoded,
                ..
            }
        ),
        AtomQuery::FactRegexMatch => matches!(
            atom,
            DagAtom::FactRegex {
                expect_match: Flag::Raised,
                ..
            }
        ),
        AtomQuery::FactRegexExclude => matches!(
            atom,
            DagAtom::FactRegex {
                expect_match: Flag::Lowered,
                ..
            }
        ),
        AtomQuery::TextRegexMatch => matches!(
            atom,
            DagAtom::SourcePrefix {
                positive: Flag::Raised,
                ..
            } | DagAtom::SourceRegex {
                expect_match: Flag::Raised,
                ..
            }
        ),
        AtomQuery::TextRegexExclude => matches!(
            atom,
            DagAtom::SourcePrefix {
                positive: Flag::Lowered,
                ..
            } | DagAtom::SourceRegex {
                expect_match: Flag::Lowered,
                ..
            }
        ),
        AtomQuery::ParentKindOnly => matches!(atom, DagAtom::ParentKindOnly(_)),
        AtomQuery::AbsentField(field) => {
            matches!(atom, DagAtom::AbsentField(found) if *found == field)
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Find the first unconsumed `DagAtom` index on `ir` satisfying `query`.
#[inline]
pub(super) fn find_atom_bit(
    ir: &ShapeIr,
    atoms_rem: AtomBitMask,
    query: AtomQuery,
) -> AtomBitLookup {
    let mut rem = atoms_rem.0;
    while rem != 0 {
        let Ok(bit) = u8::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(atom) = ir.atoms.get(usize::from(bit))
            && atom_matches_query(atom, query) == Flag::Raised
        {
            return AtomBitLookup::Bit(AtomSlotIdx(bit));
        }
    }
    AtomBitLookup::Absent
}

/// Project a `CompiledRegex` into its zero-copy canonical deterministic key.
pub(super) fn regex_key_from_compiled(re: &CompiledRegex) -> RegexKey<'_> {
    match re {
        CompiledRegex::StartsWith(prefix) => RegexKey::StartsWith(KeyByteSlice(prefix.as_ref())),
        CompiledRegex::EndsWith(suffix) => RegexKey::EndsWith(KeyByteSlice(suffix.as_ref())),
        CompiledRegex::ExactOneOf(words) => RegexKey::ExactOneOf(KeyWordSlice(words.as_ref())),
        CompiledRegex::SingleByteClass(mask) => RegexKey::SingleByteClass(KeyAsciiMask(*mask)),
        CompiledRegex::PrefixAsciiClass(data) => RegexKey::PrefixAsciiClass {
            prefix: KeyByteSlice(data.prefix.as_ref()),
            class: KeyAsciiMask(data.class),
            min_rep: KeyMinRep(data.min_rep),
        },
        CompiledRegex::AnyAsciiOrWords(data) => RegexKey::AnyAsciiOrWords {
            mask: KeyAsciiMask(data.mask),
            words: KeyWordSlice(data.words.as_ref()),
        },
        CompiledRegex::StartsWithOneOf(data) => {
            RegexKey::StartsWithOneOf(KeyWordSlice(data.prefixes.as_ref()))
        }
        CompiledRegex::Full(data) => RegexKey::Full(KeyByteSlice(data.regex.0.as_str().as_bytes())),
    }
}

/// Dense deterministic ordinal for [`Comparison`].
pub(super) const fn comparison_code(op: Comparison) -> ComparisonCode {
    let code = match op {
        Comparison::Equal => 0,
        Comparison::Unequal => 1,
        Comparison::Less => 2,
        Comparison::Greater => 3,
        Comparison::AtMost => 4,
        Comparison::AtLeast => 5,
        Comparison::Matches => 6,
        Comparison::Excludes => 7,
        Comparison::In => 8,
        Comparison::NotIn => 9,
        Comparison::StartsWith => 10,
        Comparison::NotStartsWith => 11,
        Comparison::EndsWith => 12,
        Comparison::NotEndsWith => 13,
        Comparison::Glob => 14,
        Comparison::NotGlob => 15,
    };
    ComparisonCode(code)
}

/// Build a zero-copy canonical [`ChildScanFactKey`] from a [`ChildScanFact`].
pub(super) fn child_scan_fact_key(fact: &ChildScanFact) -> ChildScanFactKey<'_> {
    match fact {
        ChildScanFact::Any => ChildScanFactKey::Any,
        ChildScanFact::Borrowed(test) => {
            let constant = match &test.expected {
                CompiledFactConst::Number(_) => FactConstKey::Bytes(KeyByteSlice(&[])),
                CompiledFactConst::Bytes(word) => FactConstKey::Bytes(KeyByteSlice(word.as_ref())),
                CompiledFactConst::ByteSet(set) => {
                    FactConstKey::ByteSet(KeyWordSlice(set.as_ref()))
                }
                CompiledFactConst::BytesCi(word) => {
                    FactConstKey::BytesCi(KeyByteSlice(word.as_ref()))
                }
                CompiledFactConst::ByteSetCi(set) => {
                    FactConstKey::ByteSetCi(KeyWordSlice(set.as_ref()))
                }
                CompiledFactConst::Regex(re) => FactConstKey::Regex(regex_key_from_compiled(re)),
            };
            ChildScanFactKey::Borrowed {
                property: test.property,
                op: comparison_code(test.operator),
                constant,
            }
        }
    }
}

/// Zero-allocation structural equality across all 14 [`DagAtom`] variants (exhaustive, zero wildcards).
fn dag_atom_eq(lhs: &DagAtom, rhs: &DagAtom) -> Flag {
    let eq = match lhs {
        DagAtom::ScopedGuards(la) => matches!(rhs, DagAtom::ScopedGuards(ra) if la == ra),
        DagAtom::Tag(la) => matches!(rhs, DagAtom::Tag(ra) if la == ra),
        DagAtom::OpExact(la) => matches!(rhs, DagAtom::OpExact(ra) if la == ra),
        DagAtom::SourceExact(la) => matches!(rhs, DagAtom::SourceExact(ra) if la == ra),
        DagAtom::SourceNotIn(la) => matches!(rhs, DagAtom::SourceNotIn(ra) if la == ra),
        DagAtom::SourcePrefix {
            prefix: lp,
            positive: lpos,
        } => matches!(
            rhs,
            DagAtom::SourcePrefix { prefix: rp, positive: rpos } if lp == rp && lpos == rpos
        ),
        DagAtom::SourceRegex {
            regex: lr,
            expect_match: le,
        } => matches!(
            rhs,
            DagAtom::SourceRegex { regex: rr, expect_match: re }
                if le == re && regex_key_from_compiled(lr) == regex_key_from_compiled(rr)
        ),
        DagAtom::FactExact {
            property: lp,
            words: lw,
        } => matches!(
            rhs,
            DagAtom::FactExact { property: rp, words: rw } if lp == rp && lw == rw
        ),
        DagAtom::FactZero(lp) => matches!(rhs, DagAtom::FactZero(rp) if lp == rp),
        DagAtom::FactNotIn {
            property: lp,
            excluded: le,
        } => matches!(
            rhs,
            DagAtom::FactNotIn { property: rp, excluded: re } if lp == rp && le == re
        ),
        DagAtom::FactRegex {
            property: lp,
            regex: lr,
            expect_match: le,
        } => matches!(
            rhs,
            DagAtom::FactRegex { property: rp, regex: rr, expect_match: re }
                if lp == rp
                    && le == re
                    && regex_key_from_compiled(lr) == regex_key_from_compiled(rr)
        ),
        DagAtom::ClosedChildScan {
            fact: lf,
            expect_exists: le,
            raw_kinds: lk,
            ..
        } => matches!(
            rhs,
            DagAtom::ClosedChildScan { fact: rf, expect_exists: re, raw_kinds: rk, .. }
                if le == re
                    && lk == rk
                    && child_scan_fact_key(lf) == child_scan_fact_key(rf)
        ),
        DagAtom::ParentKindOnly(lk) => matches!(rhs, DagAtom::ParentKindOnly(rk) if lk == rk),
        DagAtom::AbsentField(lf) => matches!(rhs, DagAtom::AbsentField(rf) if lf == rf),
    };
    if eq { Flag::Raised } else { Flag::Lowered }
}

/// Find the first unconsumed `DagAtom` on `ir` equal to `target`.
fn find_matching_dag_atom_bit(
    ir: &ShapeIr,
    atoms_rem: AtomBitMask,
    target: &DagAtom,
) -> AtomBitLookup {
    let mut rem = atoms_rem.0;
    while rem != 0 {
        let Ok(bit) = u8::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(cand) = ir.atoms.get(usize::from(bit))
            && dag_atom_eq(cand, target) == Flag::Raised
        {
            return AtomBitLookup::Bit(AtomSlotIdx(bit));
        }
    }
    AtomBitLookup::Absent
}

/// Lowers `BindingState` text entries into a dense 4-slot dispatch table.
pub(super) fn build_binding_state_key(entries: Vec<TextBranchTarget>) -> SplitKey {
    let mut table = [TRIE_EMPTY; BINDING_STATE_COUNT];
    for item in entries {
        if let ParsedEnum::Matched(state) = ParsedEnum::<BindingState>::from(item.word.0.as_ref())
            && let Some(slot) = table.get_mut(usize::from(state))
        {
            *slot = item.target;
        }
    }
    SplitKey::BindingState(Box::new(table))
}

/// Lowers `BindingAccess` text entries into a dense 5-slot dispatch table.
pub(super) fn build_binding_access_key(entries: Vec<TextBranchTarget>) -> SplitKey {
    let mut table = [TRIE_EMPTY; BINDING_ACCESS_COUNT];
    for item in entries {
        if let ParsedEnum::Matched(access) = ParsedEnum::<BindingAccess>::from(item.word.0.as_ref())
            && let Some(slot) = table.get_mut(usize::from(access))
        {
            *slot = item.target;
        }
    }
    SplitKey::BindingAccess(Box::new(table))
}

/// Appends one `KindEntry` per valid kind in `kinds` (below `max_kind`) into flat buffer `out`.
pub(super) fn push_kind_entries<'a>(
    out: &mut Vec<KindEntry<'a>>,
    kinds: &[KindBits],
    max_kind: Count,
    entry: Entry<'a>,
) {
    for &kind in kinds {
        let code = u16::from(kind);
        if usize::from(code) < max_kind.0 {
            out.push(KindEntry {
                key: KindCodeKey(code),
                entry,
            });
        }
    }
}

/// Group a sorted slice of `KindEntry` items into contiguous spans up to `max_groups`.
fn group_sorted_kind_entries(raw: &[KindEntry<'_>], max_groups: Count) -> GroupedKindSpans {
    let mut groups = Vec::with_capacity(raw.len().min(max_groups.0));
    let mut kept_entries = 0_usize;
    let mut cur_start = 0_usize;
    let mut cur_key = match raw.first() {
        Some(item) => item.key,
        None => {
            return GroupedKindSpans {
                groups,
                kept_entries: Count(0),
            };
        }
    };
    for (idx, item) in raw.iter().enumerate() {
        if item.key != cur_key {
            if groups.len() < max_groups.0 {
                groups.push(KindGroupSpan {
                    key: cur_key,
                    span: EntrySpan {
                        start: Count(cur_start),
                        len: Count(idx - cur_start),
                    },
                });
                kept_entries = idx;
            }
            cur_key = item.key;
            cur_start = idx;
        }
    }
    if groups.len() < max_groups.0 {
        groups.push(KindGroupSpan {
            key: cur_key,
            span: EntrySpan {
                start: Count(cur_start),
                len: Count(raw.len() - cur_start),
            },
        });
        kept_entries = raw.len();
    }
    GroupedKindSpans {
        groups,
        kept_entries: Count(kept_entries),
    }
}

/// Sort `raw` kind entries and group up to `max_groups` distinct keys into a flat CSR plan.
pub(super) fn build_kind_buckets_plan_bounded<'a>(
    mut raw: Vec<KindEntry<'a>>,
    max_groups: Count,
) -> KindBucketsPlan<'a> {
    if raw.is_empty() {
        return KindBucketsPlan {
            entries_flat: Vec::new(),
            groups: Vec::new(),
            overflow: Vec::new(),
        };
    }
    raw.sort_unstable_by_key(|item| item.key);
    let grouped = group_sorted_kind_entries(&raw, max_groups);
    let entries_flat = raw
        .iter()
        .take(grouped.kept_entries.0)
        .map(|item| item.entry)
        .collect();
    let overflow = raw
        .iter()
        .skip(grouped.kept_entries.0)
        .map(|item| item.entry)
        .collect();
    KindBucketsPlan {
        entries_flat,
        groups: grouped.groups,
        overflow,
    }
}

/// Sort `raw` kind entries and group up to `u16::MAX` distinct keys into a flat CSR plan.
pub(super) fn build_kind_buckets_plan<'a>(raw: Vec<KindEntry<'a>>) -> KindBucketsPlan<'a> {
    build_kind_buckets_plan_bounded(raw, Count(usize::from(u16::MAX)))
}

/// Build a `TextTrie` mapping every word in `words` to `next`.
fn build_single_branch_text_trie(
    words: WordSlice<'_>,
    next: TrieId,
    matched_cids: Vec<ClauseU16>,
) -> TextTrie {
    let entries: Vec<(Box<[u8]>, TrieId)> = words
        .0
        .iter()
        .map(|word| (Box::<[u8]>::from(word.as_ref()), next))
        .collect();
    let cids: Vec<u16> = matched_cids.into_iter().map(|cid| cid.0).collect();
    ir_builders::build_text_trie(
        TextTrieEntries(entries),
        ir_builders::build_clause_set(RawClauseIds(cids)),
    )
}

/// Build a `TextTrie` used strictly for exclusion checks (dummy target `TrieId(0)`).
fn build_exclusion_trie(excluded: WordSlice<'_>) -> TextTrie {
    let entries: Vec<(Box<[u8]>, TrieId)> = excluded
        .0
        .iter()
        .map(|word| (Box::<[u8]>::from(word.as_ref()), TrieId(0)))
        .collect();
    ir_builders::build_text_trie(TextTrieEntries(entries), ir_builders::empty_clause_set())
}

/// Convert `words` into owned `TextBranchTarget` items all pointing to `next`.
fn make_branch_targets(words: WordSlice<'_>, next: TrieId) -> Vec<TextBranchTarget> {
    words
        .0
        .iter()
        .map(|word| TextBranchTarget {
            word: ByteBox(Box::<[u8]>::from(word.as_ref())),
            target: next,
        })
        .collect()
}

/// Lower one [`DagAtom::FactExact`] into its typed [`SplitKey`].
fn build_fact_exact_split_key(
    property: SyntaxProperty,
    binding_target_source: BindingTargetSource,
    words: WordSlice<'_>,
    next: TrieId,
    matched_cids: Vec<ClauseU16>,
) -> SplitKey {
    match property {
        SyntaxProperty::BindingState => build_binding_state_key(make_branch_targets(words, next)),
        SyntaxProperty::BindingAccess => build_binding_access_key(make_branch_targets(words, next)),
        SyntaxProperty::BindingTarget => {
            let trie = build_single_branch_text_trie(words, next, matched_cids);
            match binding_target_source {
                BindingTargetSource::Verbatim => SplitKey::BindingTargetText(trie),
                BindingTargetSource::MayBeSynthetic => SplitKey::BindingTarget(trie),
            }
        }
        SyntaxProperty::QualifiedName => {
            SplitKey::QualifiedName(build_single_branch_text_trie(words, next, matched_cids))
        }
        SyntaxProperty::BindingKind => {
            SplitKey::BindingKind(build_single_branch_text_trie(words, next, matched_cids))
        }
        SyntaxProperty::StaticName
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::ScopeId
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference
        | SyntaxProperty::ConstantKey => {
            SplitKey::StaticName(build_single_branch_text_trie(words, next, matched_cids))
        }
    }
}

/// Emit `TrieNode` for `FactNotIn`, `FactRegex`, `ClosedChildScan`, `ParentKindOnly`, or `AbsentField`.
fn build_structural_atom_node(
    atom: &DagAtom,
    next: TrieId,
    wildcard: TrieId,
    matched_cids: Vec<ClauseU16>,
) -> TrieNode {
    match atom {
        DagAtom::FactNotIn { property, excluded } => {
            let excluded = build_exclusion_trie(WordSlice(excluded.0.as_ref()));
            let key = if *property == SyntaxProperty::StringDecoded {
                SplitKey::NotInStringDecoded { excluded, next }
            } else {
                SplitKey::NotInStaticName { excluded, next }
            };
            TrieNode::Split { key, wildcard }
        }
        DagAtom::FactRegex {
            property,
            regex,
            expect_match,
        } => TrieNode::Split {
            key: SplitKey::FactRegex(Box::new(FactRegexSplit {
                property: *property,
                regex: regex.clone(),
                expect_match: *expect_match,
                next,
            })),
            wildcard,
        },
        DagAtom::ClosedChildScan {
            kinds,
            fact,
            expect_exists,
            ..
        } => TrieNode::ChildFactScan(Box::new(ChildFactScanData {
            kinds: kinds.clone(),
            fact: fact.clone(),
            expect_exists: *expect_exists,
            next,
            wildcard,
        })),
        DagAtom::ParentKindOnly(kinds) => {
            let pairs: Vec<(u16, TrieId)> =
                kinds.iter().map(|&kind| (u16::from(kind), next)).collect();
            let cids: Vec<u16> = matched_cids.into_iter().map(|cid| cid.0).collect();
            TrieNode::Split {
                key: SplitKey::ParentKind(ir_builders::build_kind_lut(
                    KindLutPairs(pairs),
                    ir_builders::build_clause_set(RawClauseIds(cids)),
                )),
                wildcard,
            }
        }
        DagAtom::AbsentField(field) => TrieNode::Field {
            field: *field,
            by_kind: KindLut::Empty,
            any_kind: TRIE_EMPTY,
            absent: next,
            multi_only: TRIE_EMPTY,
            wildcard,
            stream_children: Flag::Lowered,
        },
        DagAtom::ScopedGuards(_)
        | DagAtom::Tag(_)
        | DagAtom::OpExact(_)
        | DagAtom::SourceExact(_)
        | DagAtom::SourceNotIn(_)
        | DagAtom::SourcePrefix { .. }
        | DagAtom::SourceRegex { .. }
        | DagAtom::FactExact { .. }
        | DagAtom::FactZero(_) => TrieNode::ResetToRoot { next },
    }
}

/// Exhaustively emit the [`TrieNode`] for one drained [`DagAtom`] (ZERO wildcard arm!).
pub(super) fn build_node_for_atom(
    atom: &DagAtom,
    binding_target_source: BindingTargetSource,
    next: TrieId,
    wildcard: TrieId,
    matched_cids: Vec<ClauseU16>,
) -> TrieNode {
    match atom {
        DagAtom::ScopedGuards(guards) => TrieNode::Split {
            key: SplitKey::ScopedGuards(Box::new(ScopedGuardsSplit {
                req: guards.req,
                forbid: guards.forbid,
                next,
            })),
            wildcard,
        },
        DagAtom::Tag(tag) => TrieNode::Split {
            key: SplitKey::Tag(KindLut::One(u16::from(*tag), next)),
            wildcard,
        },
        DagAtom::OpExact(words) => TrieNode::Split {
            key: SplitKey::Op(build_single_branch_text_trie(
                WordSlice(words.0.as_ref()),
                next,
                matched_cids,
            )),
            wildcard,
        },
        DagAtom::SourceExact(words) => TrieNode::Split {
            key: SplitKey::Text(build_single_branch_text_trie(
                WordSlice(words.0.as_ref()),
                next,
                matched_cids,
            )),
            wildcard,
        },
        DagAtom::SourceNotIn(excluded) => TrieNode::Split {
            key: SplitKey::NotInText {
                excluded: build_exclusion_trie(WordSlice(excluded.0.as_ref())),
                next,
            },
            wildcard,
        },
        DagAtom::SourcePrefix { prefix, positive } => TrieNode::Split {
            key: SplitKey::TextRegex(Box::new(TextRegexSplit {
                regex: CompiledRegex::StartsWith(Box::<[u8]>::from(prefix.0.as_ref())),
                expect_match: *positive,
                next,
            })),
            wildcard,
        },
        DagAtom::SourceRegex {
            regex,
            expect_match,
        } => TrieNode::Split {
            key: SplitKey::TextRegex(Box::new(TextRegexSplit {
                regex: regex.clone(),
                expect_match: *expect_match,
                next,
            })),
            wildcard,
        },
        DagAtom::FactExact { property, words } => TrieNode::Split {
            key: build_fact_exact_split_key(
                *property,
                binding_target_source,
                WordSlice(words.0.as_ref()),
                next,
                matched_cids,
            ),
            wildcard,
        },
        DagAtom::FactZero(property) => TrieNode::Split {
            key: SplitKey::FactZero {
                property: *property,
                next,
            },
            wildcard,
        },
        DagAtom::FactNotIn { .. }
        | DagAtom::FactRegex { .. }
        | DagAtom::ClosedChildScan { .. }
        | DagAtom::ParentKindOnly(_)
        | DagAtom::AbsentField(_) => build_structural_atom_node(atom, next, wildcard, matched_cids),
    }
}

/// Exhaustively plan draining the next unconsumed [`DagAtom`] across `entries`.
pub(super) fn plan_drain_remaining_dag_atom<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
) -> SplitPlan<'a> {
    let mut picked = PickedAtom::Absent;
    for entry in entries {
        if entry.atoms_rem.0 != 0
            && let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(entry)
            && let Ok(bit) = usize::try_from(entry.atoms_rem.0.trailing_zeros())
            && let Some(atom) = shape_ir.atoms.get(bit)
        {
            picked = PickedAtom::Atom(atom);
            break;
        }
    }
    let PickedAtom::Atom(atom) = picked else {
        return SplitPlan::Leaf;
    };
    let marks_text_or_op = matches!(
        atom,
        DagAtom::OpExact(_) | DagAtom::SourceExact(_) | DagAtom::FactExact { .. }
    );
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    let mut matched_cids = Vec::with_capacity(entries.len());
    for &entry in entries {
        if entry.atoms_rem.0 != 0
            && let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(&entry)
            && let AtomBitLookup::Bit(bit) =
                find_matching_dag_atom_bit(shape_ir, entry.atoms_rem, atom)
        {
            let mut next = consume_atom(entry, bit);
            if marks_text_or_op {
                next.text_or_op = Flag::Raised;
            }
            matched_cids.push(entry.cid);
            matched.push(next);
        } else {
            wildcard.push(entry);
        }
    }
    let live = ir_builders::build_clause_set(RawClauseIds(
        entries.iter().map(|entry| entry.cid.0).collect::<Vec<_>>(),
    ));
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::DrainAtom { atom, matched_cids },
        live,
        matched,
        wildcard,
        next_ctx: ctx,
    }))
}
