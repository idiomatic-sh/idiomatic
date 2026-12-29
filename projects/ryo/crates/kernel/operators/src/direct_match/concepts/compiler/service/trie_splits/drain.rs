//! Exhaustive `DagAtom` drain and shared single-IR entry helpers for `DecisionDag` compilation.
//!
//! [`drain_remaining_dag_atom`] matches every variant of [`DagAtom`] with **zero wildcards**:
//! adding any new `DagAtom` forces a `rustc` compile error here until `DecisionDag` executes it.

use super::super::super::types::{BuildCtx, Entry, TrieBuildState, TrieChoice};
use super::super::dag_ir::{ClauseIr, DagAtom, ShapeIr};
use super::super::trie_select;
use super::{build_binding_access_key, build_binding_state_key};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledRegex, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_ir::trie::{
    ChildFactScanData, ChildScanFact, ClauseSet, FactRegexSplit, KindLut, ScopedGuardsSplit,
    SplitKey, TextRegexSplit, TextTrie, TrieNode,
};
use crate::direct_match::schema::ClauseScopedGuards;
use crate::direct_match::schema::internal::CompiledShape;
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::BindingTargetSource;

/// Active view of an [`Entry`]'s current shape during `DecisionDag` compilation.
pub(in super::super) enum ActiveShapeIr<'a> {
    /// Lowered single-IR AST node (`ClauseIr::Node` at `AtOrBelowRoot`).
    Ir(&'a ShapeIr),
    /// Unlowered `CompiledShape` (`ClauseIr::Passthrough` or `TrieAscent::AscendedParent` filter view).
    Raw(&'a CompiledShape),
}

/// Lookup outcome when searching an active [`ShapeIr`]'s unconsumed `DagAtom`s.
#[derive(Clone, Copy)]
pub(in super::super) enum AtomBitLookup {
    /// No unconsumed `DagAtom` matched the predicate.
    Absent,
    /// First matching unconsumed `DagAtom` index (`0..64`).
    Bit(usize),
}

/// Resolve the active [`ActiveShapeIr`] view for `entry`.
#[inline]
pub(in super::super) fn active_shape_ir<'a>(entry: &Entry<'a>) -> ActiveShapeIr<'a> {
    if entry.node_idx != u16::MAX
        && let ClauseIr::Node(ir) = entry.ir
        && let Some(node_ir) = ir.nodes.get(usize::from(entry.node_idx))
    {
        ActiveShapeIr::Ir(node_ir)
    } else {
        ActiveShapeIr::Raw(entry.raw_shape)
    }
}

/// Return `entry` with `DagAtom` ordinal `bit` cleared from `atoms_rem` (and `root_atoms_rem` if at root).
#[inline]
pub(in super::super) fn consume_atom(mut entry: Entry<'_>, bit: usize) -> Entry<'_> {
    if bit < 64 {
        let mask = !(1_u64 << bit);
        entry.atoms_rem &= mask;
        if entry.node_idx == 0 {
            entry.root_atoms_rem &= mask;
        }
    }
    entry
}

/// Find the first unconsumed `DagAtom` index on `ir` satisfying `pred`.
#[inline]
pub(in super::super) fn find_atom_bit(
    ir: &ShapeIr,
    atoms_rem: u64,
    mut pred: impl FnMut(&DagAtom) -> Flag,
) -> AtomBitLookup {
    let mut rem = atoms_rem;
    while rem != 0 {
        let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(atom) = ir.atoms.get(bit)
            && pred(atom) == Flag::Raised
        {
            return AtomBitLookup::Bit(bit);
        }
    }
    AtomBitLookup::Absent
}

/// Canonical deterministic equality key for deduplicating `CompiledRegex` predicates across clauses.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum RegexKey {
    /// `CompiledRegex::StartsWith`.
    StartsWith(Box<[u8]>),
    /// `CompiledRegex::EndsWith`.
    EndsWith(Box<[u8]>),
    /// `CompiledRegex::ExactOneOf`.
    ExactOneOf(Box<[Box<[u8]>]>),
    /// `CompiledRegex::SingleByteClass`.
    SingleByteClass([u64; 2]),
    /// `CompiledRegex::PrefixAsciiClass`.
    PrefixAsciiClass(Box<[u8]>, [u64; 2], u8),
    /// `CompiledRegex::AnyAsciiOrWords`.
    AnyAsciiOrWords([u64; 2], Box<[Box<[u8]>]>),
    /// `CompiledRegex::StartsWithOneOf`.
    StartsWithOneOf(Box<[Box<[u8]>]>),
    /// `CompiledRegex::Full` keyed by canonical pattern source string.
    Full(Box<str>),
}

impl RegexKey {
    /// Project a `CompiledRegex` into its canonical deterministic key.
    pub(super) fn from_compiled(re: &CompiledRegex) -> Self {
        match re {
            CompiledRegex::StartsWith(prefix) => Self::StartsWith(prefix.clone()),
            CompiledRegex::EndsWith(suffix) => Self::EndsWith(suffix.clone()),
            CompiledRegex::ExactOneOf(words) => Self::ExactOneOf(words.clone()),
            CompiledRegex::SingleByteClass(mask) => Self::SingleByteClass(*mask),
            CompiledRegex::PrefixAsciiClass(data) => {
                Self::PrefixAsciiClass(data.prefix.clone(), data.class, data.min_rep)
            }
            CompiledRegex::AnyAsciiOrWords(data) => {
                Self::AnyAsciiOrWords(data.mask, data.words.clone())
            }
            CompiledRegex::StartsWithOneOf(data) => Self::StartsWithOneOf(data.prefixes.clone()),
            CompiledRegex::Full(data) => Self::Full(data.regex.as_str().into()),
        }
    }
}

/// Canonical equality key for a borrowed-text `CompiledFactConst`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum FactConstKey {
    /// Exact byte slice.
    Bytes(Box<[u8]>),
    /// Sorted deduplicated byte-slice set.
    ByteSet(Box<[Box<[u8]>]>),
    /// Lowercased ASCII byte slice.
    BytesCi(Box<[u8]>),
    /// Sorted lowercased ASCII byte-slice set.
    ByteSetCi(Box<[Box<[u8]>]>),
    /// Regex/affix predicate.
    Regex(RegexKey),
}

/// Dense deterministic ordinal for [`Comparison`].
pub(super) const fn comparison_code(op: Comparison) -> u8 {
    match op {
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
    }
}

/// Project a `ChildScanFact` into a canonical key for deduplicating `ClosedChildScan` atoms.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum ChildScanFactKey {
    /// Kind-only child scan.
    Any,
    /// Borrowed-text fact predicate `(property, comparison_code, const_key)`.
    Borrowed(SyntaxProperty, u8, FactConstKey),
}

/// Build a canonical [`ChildScanFactKey`] from a [`ChildScanFact`].
pub(super) fn child_scan_fact_key(fact: &ChildScanFact) -> ChildScanFactKey {
    match fact {
        ChildScanFact::Any => ChildScanFactKey::Any,
        ChildScanFact::Borrowed(test) => {
            let const_key = match &test.expected {
                CompiledFactConst::Number(_) => FactConstKey::Bytes(Box::new([])),
                CompiledFactConst::Bytes(word) => FactConstKey::Bytes(word.clone()),
                CompiledFactConst::ByteSet(set) => {
                    let mut words = set.to_vec();
                    words.sort_unstable();
                    words.dedup();
                    FactConstKey::ByteSet(words.into_boxed_slice())
                }
                CompiledFactConst::BytesCi(word) => FactConstKey::BytesCi(word.clone()),
                CompiledFactConst::ByteSetCi(set) => {
                    let mut words = set.to_vec();
                    words.sort_unstable();
                    words.dedup();
                    FactConstKey::ByteSetCi(words.into_boxed_slice())
                }
                CompiledFactConst::Regex(re) => FactConstKey::Regex(RegexKey::from_compiled(re)),
            };
            ChildScanFactKey::Borrowed(test.property, comparison_code(test.operator), const_key)
        }
    }
}

/// Canonical equality key across all 14 [`DagAtom`] variants for shared multi-entry draining.
#[derive(Clone, Debug, PartialEq, Eq)]
enum DagAtomKey {
    /// Hoisted scoped-ancestor guard bitmask.
    ScopedGuards(ClauseScopedGuards),
    /// Single exact operator tag.
    Tag(KindBits),
    /// Bounded positive operator-spelling allow-set.
    OpExact(Box<[Box<[u8]>]>),
    /// Bounded positive exact source-text allow-set.
    SourceExact(Box<[Box<[u8]>]>),
    /// Negated exact source-text exclusion set.
    SourceNotIn(Box<[Box<[u8]>]>),
    /// Source-text prefix check (`positive` flag).
    SourcePrefix(Box<[u8]>, Flag),
    /// Non-prefix source-text regex/affix check (`expect_match` flag).
    SourceRegex(RegexKey, Flag),
    /// Exact positive syntax fact set.
    FactExact(SyntaxProperty, Box<[Box<[u8]>]>),
    /// Zero-valued numeric syntax fact check.
    FactZero(SyntaxProperty),
    /// Negated exact syntax fact exclusion set.
    FactNotIn(SyntaxProperty, Box<[Box<[u8]>]>),
    /// Borrowed-text syntax fact regex/affix check.
    FactRegex(SyntaxProperty, RegexKey, Flag),
    /// Closed direct unfielded node-only child existence/absence scan.
    ClosedChildScan(Box<[u16]>, ChildScanFactKey, Flag),
    /// Closed direct immediate-parent kind guard.
    ParentKindOnly(Box<[u16]>),
    /// Closed absent direct named-field guard.
    AbsentField(FieldCode),
}

/// Normalize a slice of byte words into a canonically sorted deduplicated boxed slice.
fn canonical_words(words: &[Box<[u8]>]) -> Box<[Box<[u8]>]> {
    let mut out = words.to_vec();
    out.sort_unstable();
    out.dedup();
    out.into_boxed_slice()
}

/// Normalize a slice of `KindBits` into a canonically sorted deduplicated `u16` slice.
fn canonical_kinds(kinds: &[KindBits]) -> Box<[u16]> {
    let mut out: Vec<u16> = kinds.iter().map(|&kind| u16::from(kind)).collect();
    out.sort_unstable();
    out.dedup();
    out.into_boxed_slice()
}

/// Project any [`DagAtom`] into its canonical [`DagAtomKey`] (exhaustive, zero wildcards).
fn atom_key(atom: &DagAtom) -> DagAtomKey {
    match atom {
        DagAtom::ScopedGuards(guards) => DagAtomKey::ScopedGuards(*guards),
        DagAtom::Tag(tag) => DagAtomKey::Tag(*tag),
        DagAtom::OpExact(words) => DagAtomKey::OpExact(canonical_words(words)),
        DagAtom::SourceExact(words) => DagAtomKey::SourceExact(canonical_words(words)),
        DagAtom::SourceNotIn(words) => DagAtomKey::SourceNotIn(canonical_words(words)),
        DagAtom::SourcePrefix { prefix, positive } => {
            DagAtomKey::SourcePrefix(prefix.clone(), *positive)
        }
        DagAtom::SourceRegex {
            regex,
            expect_match,
        } => DagAtomKey::SourceRegex(RegexKey::from_compiled(regex), *expect_match),
        DagAtom::FactExact { property, words } => {
            DagAtomKey::FactExact(*property, canonical_words(words))
        }
        DagAtom::FactZero(property) => DagAtomKey::FactZero(*property),
        DagAtom::FactNotIn { property, excluded } => {
            DagAtomKey::FactNotIn(*property, canonical_words(excluded))
        }
        DagAtom::FactRegex {
            property,
            regex,
            expect_match,
        } => DagAtomKey::FactRegex(*property, RegexKey::from_compiled(regex), *expect_match),
        DagAtom::ClosedChildScan {
            fact,
            expect_exists,
            raw_kinds,
            ..
        } => DagAtomKey::ClosedChildScan(
            canonical_kinds(raw_kinds),
            child_scan_fact_key(fact),
            *expect_exists,
        ),
        DagAtom::ParentKindOnly(kinds) => DagAtomKey::ParentKindOnly(canonical_kinds(kinds)),
        DagAtom::AbsentField(field) => DagAtomKey::AbsentField(*field),
    }
}

/// Build a `TextTrie` mapping every word in `words` to `next`.
fn build_single_branch_text_trie(
    words: &[Box<[u8]>],
    next: TrieId,
    matched_cids: Vec<u16>,
) -> TextTrie {
    let entries: Vec<(Box<[u8]>, TrieId)> = words.iter().map(|word| (word.clone(), next)).collect();
    TextTrie::from_entries(entries, ClauseSet::from(matched_cids))
}

/// Build a `TextTrie` used strictly for exclusion checks (dummy target `TrieId(0)`).
fn build_exclusion_trie(excluded: &[Box<[u8]>]) -> TextTrie {
    let entries: Vec<(Box<[u8]>, TrieId)> = excluded
        .iter()
        .map(|word| (word.clone(), TrieId(0)))
        .collect();
    TextTrie::from_entries(entries, ClauseSet::empty())
}

/// Lower one [`DagAtom::FactExact`] into its typed [`SplitKey`].
fn build_fact_exact_split_key(
    property: SyntaxProperty,
    binding_target_source: BindingTargetSource,
    words: &[Box<[u8]>],
    next: TrieId,
    matched_cids: Vec<u16>,
) -> SplitKey {
    let entries: Vec<(Box<[u8]>, TrieId)> = words.iter().map(|word| (word.clone(), next)).collect();
    match property {
        SyntaxProperty::BindingState => build_binding_state_key(entries),
        SyntaxProperty::BindingAccess => build_binding_access_key(entries),
        SyntaxProperty::BindingTarget => {
            let trie = TextTrie::from_entries(entries, ClauseSet::from(matched_cids));
            match binding_target_source {
                BindingTargetSource::Verbatim => SplitKey::BindingTargetText(trie),
                BindingTargetSource::MayBeSynthetic => SplitKey::BindingTarget(trie),
            }
        }
        SyntaxProperty::QualifiedName => SplitKey::QualifiedName(TextTrie::from_entries(
            entries,
            ClauseSet::from(matched_cids),
        )),
        SyntaxProperty::BindingKind => SplitKey::BindingKind(TextTrie::from_entries(
            entries,
            ClauseSet::from(matched_cids),
        )),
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
        | SyntaxProperty::ConstantKey => SplitKey::StaticName(TextTrie::from_entries(
            entries,
            ClauseSet::from(matched_cids),
        )),
    }
}

/// Build a `TrieNode::Split` wrapping `key` and `wildcard`.
fn split_node(key: SplitKey, wildcard: TrieId) -> TrieNode {
    TrieNode::Split { key, wildcard }
}

/// Build a `TrieNode::Split` for `SplitKey::TextRegex`.
fn text_regex_node(
    regex: CompiledRegex,
    expect_match: Flag,
    next: TrieId,
    wildcard: TrieId,
) -> TrieNode {
    split_node(
        SplitKey::TextRegex(Box::new(TextRegexSplit {
            regex,
            expect_match,
            next,
        })),
        wildcard,
    )
}

/// Exhaustively emit the [`TrieNode`] for one drained [`DagAtom`] (ZERO wildcard arm!).
fn build_node_for_atom(
    atom: &DagAtom,
    binding_target_source: BindingTargetSource,
    next: TrieId,
    wildcard: TrieId,
    matched_cids: Vec<u16>,
) -> TrieNode {
    match atom {
        DagAtom::ScopedGuards(guards) => split_node(
            SplitKey::ScopedGuards(Box::new(ScopedGuardsSplit {
                req: guards.req,
                forbid: guards.forbid,
                next,
            })),
            wildcard,
        ),
        DagAtom::Tag(tag) => {
            split_node(SplitKey::Tag(KindLut::One(u16::from(*tag), next)), wildcard)
        }
        DagAtom::OpExact(words) => split_node(
            SplitKey::Op(build_single_branch_text_trie(words, next, matched_cids)),
            wildcard,
        ),
        DagAtom::SourceExact(words) => split_node(
            SplitKey::Text(build_single_branch_text_trie(words, next, matched_cids)),
            wildcard,
        ),
        DagAtom::SourceNotIn(excluded) => split_node(
            SplitKey::NotInText {
                excluded: build_exclusion_trie(excluded),
                next,
            },
            wildcard,
        ),
        DagAtom::SourcePrefix { prefix, positive } => text_regex_node(
            CompiledRegex::StartsWith(prefix.clone()),
            *positive,
            next,
            wildcard,
        ),
        DagAtom::SourceRegex {
            regex,
            expect_match,
        } => text_regex_node(regex.clone(), *expect_match, next, wildcard),
        DagAtom::FactExact { property, words } => split_node(
            build_fact_exact_split_key(*property, binding_target_source, words, next, matched_cids),
            wildcard,
        ),
        DagAtom::FactZero(property) => split_node(
            SplitKey::FactZero {
                property: *property,
                next,
            },
            wildcard,
        ),
        DagAtom::FactNotIn { property, excluded } => {
            let excluded = build_exclusion_trie(excluded);
            let key = if *property == SyntaxProperty::StringDecoded {
                SplitKey::NotInStringDecoded { excluded, next }
            } else {
                SplitKey::NotInStaticName { excluded, next }
            };
            split_node(key, wildcard)
        }
        DagAtom::FactRegex {
            property,
            regex,
            expect_match,
        } => split_node(
            SplitKey::FactRegex(Box::new(FactRegexSplit {
                property: *property,
                regex: regex.clone(),
                expect_match: *expect_match,
                next,
            })),
            wildcard,
        ),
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
            split_node(
                SplitKey::ParentKind(KindLut::from_pairs(pairs, ClauseSet::from(matched_cids))),
                wildcard,
            )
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
    }
}

/// Selection outcome for [`drain_remaining_dag_atom`].
enum PickedAtom<'a> {
    /// Every entry at this trie node has zero remaining `DagAtom`s.
    None,
    /// First unconsumed `DagAtom` to drain.
    Atom(&'a DagAtom),
}

/// Exhaustively drain the next unconsumed [`DagAtom`] across `entries`.
///
/// Guarantees that no `NodeOnly` entry can leave a shape level with `atoms_rem != 0`.
pub(in super::super) fn drain_remaining_dag_atom(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    let mut picked = PickedAtom::None;
    for entry in entries {
        if entry.atoms_rem != 0
            && let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(entry)
            && let Ok(bit) = usize::try_from(entry.atoms_rem.trailing_zeros())
            && let Some(atom) = shape_ir.atoms.get(bit)
        {
            picked = PickedAtom::Atom(atom);
            break;
        }
    }
    let PickedAtom::Atom(atom) = picked else {
        return TrieChoice::Unbuilt;
    };
    let target_key = atom_key(atom);
    let marks_text_or_op = matches!(
        atom,
        DagAtom::OpExact(_) | DagAtom::SourceExact(_) | DagAtom::FactExact { .. }
    );
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    let mut matched_cids = Vec::with_capacity(entries.len());
    for &entry in entries {
        if entry.atoms_rem != 0
            && let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(&entry)
            && let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |cand| {
                if atom_key(cand) == target_key {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            })
        {
            let mut next = consume_atom(entry, bit);
            if marks_text_or_op {
                next.text_or_op = Flag::Raised;
            }
            matched_cids.push(entry.cid.0);
            matched.push(next);
        } else {
            wildcard.push(entry);
        }
    }
    let next = state.build_node(&matched, ctx);
    let wild_id = state.build_node(&wildcard, ctx);
    let node = build_node_for_atom(atom, ctx.binding_target_source, next, wild_id, matched_cids);
    TrieChoice::Built(state.alloc(node, trie_select::live_set(entries)))
}
