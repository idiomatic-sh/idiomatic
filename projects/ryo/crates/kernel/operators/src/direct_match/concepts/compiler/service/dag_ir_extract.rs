//! Atom extraction and pre-strip filter hint computation for single-IR `ClauseIr` lowering.

use super::{classify, gates, trie_select, trie_select_fields};
use crate::direct_match::concepts::compiler_dag_ir::constants::{
    MAX_FACT_EXACT_WORDS, MAX_OP_EXACT_WORDS, MAX_SOURCE_EXACT_WORDS, NO_CHILD_KIND_ATOM,
    SELECTIVE_SOURCE_MAX_WORDS,
};
use crate::direct_match::concepts::compiler_dag_ir::schema::{
    DagAtom, FactAtomClass, ScreenPruneHints, ShapeFilterHints, ThroughFieldEntry,
};
use crate::direct_match::concepts::compiler_dag_ir::types::RequiredByteMask;
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerBytes, ThroughFieldKinds, WordList,
};
use crate::direct_match::concepts::compiler_trie::types::ParentKinds;
use crate::direct_match::concepts::program_ir::schema::{
    BorrowedTextFact, ClauseScopedGuards, CompiledShape,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, LineExact,
    OpSpellingFilter, RequiredNeedle, SlotTarget,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge};
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{CaptureMode, Comparison, EdgePath, MatchElement, Navigation};
use std::collections::BTreeSet;
use std::mem;

/// Precompute screen-pruning hints from `root` before `DagAtom` extraction empties `draft.root`.
pub(super) fn compute_screen_prune_hints(root: &CompiledShape) -> ScreenPruneHints {
    let keeps_heavy_fact_screen = if root.element == MatchElement::Node
        && root
            .fact_tests
            .iter()
            .chain(root.edges.iter().flat_map(|ed| ed.target.fact_tests.iter()))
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
    let has_src = root.source_one_of.len() == 1
        && root
            .source_one_of
            .first()
            .is_some_and(|first| !first.is_empty() && first.len() <= SELECTIVE_SOURCE_MAX_WORDS);
    let has_name_fact = root.fact_tests.iter().any(|ft| {
        matches!(
            ft.property,
            SyntaxProperty::StaticName
                | SyntaxProperty::QualifiedName
                | SyntaxProperty::BindingTarget
        ) && matches!(ft.operator, Comparison::Equal | Comparison::In)
    });
    let has_selective_root_filter = if has_src || has_name_fact {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let has_expensive_root_edge = if root.edges.iter().any(|edge| {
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
    };
    ScreenPruneHints {
        keeps_heavy_fact_screen,
        has_selective_root_filter,
        has_expensive_root_edge,
    }
}

/// Compute the 256-bit presence mask of bytes appearing in a single needle alternative.
pub(super) fn bytes_presence_mask(bytes: CompilerBytes<'_>) -> RequiredByteMask {
    let mut mask = [0_u64; 4];
    for &byte in bytes.0 {
        if let Some(word) = mask.get_mut(usize::from(byte >> 6_u8)) {
            *word |= 1_u64 << (byte & 63_u8);
        }
    }
    RequiredByteMask(mask)
}

/// Compute the 256-bit mask of bytes present in every alternative of one required needle group.
pub(super) fn needle_common_byte_mask(alts: &[CompiledNeedle]) -> RequiredByteMask {
    if alts.is_empty() {
        return RequiredByteMask([0_u64; 4]);
    }
    let mut common = [u64::MAX; 4];
    for alt in alts {
        let bytes = alt.as_ref();
        if bytes.is_empty() {
            return RequiredByteMask([0_u64; 4]);
        }
        let alt_mask = bytes_presence_mask(CompilerBytes(bytes)).0;
        common[0] &= alt_mask[0];
        common[1] &= alt_mask[1];
        common[2] &= alt_mask[2];
        common[3] &= alt_mask[3];
        if common == [0_u64; 4] {
            break;
        }
    }
    RequiredByteMask(common)
}

/// Compute the 256-bit mask of bytes present in every alternative of a required needle group.
pub(super) fn shape_required_byte_mask(shape: &CompiledShape) -> RequiredByteMask {
    let mut required = [0_u64; 4];
    for RequiredNeedle::AnyOf(alts) in &shape.required_needles {
        let common = needle_common_byte_mask(alts).0;
        required[0] |= common[0];
        required[1] |= common[1];
        required[2] |= common[2];
        required[3] |= common[3];
    }
    RequiredByteMask(required)
}

/// Return `Flag::Raised` for properties lowered into exact-set `DagAtom::FactExact`.
const fn is_dag_exact_fact_prop(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
        SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingTarget
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` for properties lowered into zero-check `DagAtom::FactZero`.
const fn is_dag_zero_fact_prop(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
        SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` iff `target` is a closed direct child target (`<= 1` borrowed-text fact).
pub(super) fn is_closed_child_target(target: &CompiledShape) -> Flag {
    let ok = target.element == MatchElement::Node
        && target.capture == CaptureMode::Local
        && matches!(target.capture_pattern, CapturePattern::Whole)
        && target.has_captures == Flag::Lowered
        && target.uses_index == Flag::Lowered
        && target.edges.is_empty()
        && target.tags.is_empty()
        && matches!(target.op_spellings, OpSpellingFilter::Any)
        && target.exclude_op_spellings.is_empty()
        && target.source_one_of.is_empty()
        && target.exclude_source_one_of.is_empty()
        && target.matches.is_empty()
        && target.excludes.is_empty()
        && target.fact_or_tests.is_empty()
        && target.join_tests.is_empty()
        && target.field_index_tests.is_empty()
        && target.line_head == Flag::Lowered
        && matches!(target.line_exact, LineExact::Any)
        && target.requires_after == Flag::Lowered
        && target.requires_before == Flag::Lowered
        && target.fact_tests.len() <= 1
        && target.fact_tests.first().is_none_or(|ft| {
            BorrowedTextFact::from(ft.property).0 == Flag::Raised
                && !matches!(ft.expected, CompiledFactConst::Number(_))
        });
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` iff `root` has any live slot capture in `live_slots`.
pub(super) fn shape_binds_live_slot(root: &CompiledShape, live_slots: &BTreeSet<Count>) -> Flag {
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        let here = match shape.capture {
            CaptureMode::Project => live_slots.contains(&Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => live_slots.contains(&slot),
            CaptureMode::Local => false,
        };
        if here {
            return Flag::Raised;
        }
        stack.extend(
            shape
                .edges
                .iter()
                .filter(|ed| classify::bind_seal(ed.seal) == Flag::Raised)
                .map(|ed| &ed.target),
        );
    }
    Flag::Lowered
}

/// Compute `has_local_vm_work` on `vm_shape` AFTER `DagAtom`s and `dag_fields` have been extracted.
pub(super) fn shape_has_local_vm_work(vm_shape: &CompiledShape, whole_capture: SlotTarget) -> Flag {
    let non_whole_cap = !matches!(vm_shape.capture_pattern, CapturePattern::Whole)
        || (vm_shape.capture != CaptureMode::Local && matches!(whole_capture, SlotTarget::Absent));
    let has = non_whole_cap
        || !vm_shape.tags.is_empty()
        || !matches!(vm_shape.op_spellings, OpSpellingFilter::Any)
        || !vm_shape.exclude_op_spellings.is_empty()
        || !vm_shape.source_one_of.is_empty()
        || !vm_shape.exclude_source_one_of.is_empty()
        || !vm_shape.matches.is_empty()
        || !vm_shape.excludes.is_empty()
        || !vm_shape.fact_tests.is_empty()
        || !vm_shape.fact_or_tests.is_empty()
        || !vm_shape.join_tests.is_empty()
        || !vm_shape.field_index_tests.is_empty()
        || vm_shape.line_head == Flag::Raised
        || !matches!(vm_shape.line_exact, LineExact::Any)
        || !vm_shape.edges.is_empty();
    if has { Flag::Raised } else { Flag::Lowered }
}

/// Classify a single `CompiledFactTest` into a `DagAtom`, a `NotIn` union contribution, or VM-only.
/// Caller guarantees any `ByteSet` eligible for `FactExact` contains no empty byte slices.
pub(super) fn classify_fact_atom(ft: CompiledFactTest) -> FactAtomClass {
    let prop = ft.property;
    let op = ft.operator;
    let is_not_in_prop = matches!(
        prop,
        SyntaxProperty::StaticName | SyntaxProperty::StringDecoded
    );
    if is_not_in_prop {
        match (op, ft.expected) {
            (Comparison::NotIn, CompiledFactConst::ByteSet(set)) if !set.is_empty() => {
                return if prop == SyntaxProperty::StaticName {
                    FactAtomClass::NotInStaticSet(WordList(set))
                } else {
                    FactAtomClass::NotInDecodedSet(WordList(set))
                };
            }
            (Comparison::Unequal, CompiledFactConst::Bytes(word)) => {
                return if prop == SyntaxProperty::StaticName {
                    FactAtomClass::NotInStaticSingle(ByteBox(word))
                } else {
                    FactAtomClass::NotInDecodedSingle(ByteBox(word))
                };
            }
            (operator, expected) => {
                return classify_non_not_in_fact(CompiledFactTest {
                    property: prop,
                    operator,
                    expected,
                });
            }
        }
    }
    classify_non_not_in_fact(ft)
}

/// Classify non-`NotIn` fact tests (`FactExact`, `FactZero`, `FactRegex`, or `VmOnly`).
fn classify_non_not_in_fact(ft: CompiledFactTest) -> FactAtomClass {
    let prop = ft.property;
    let op = ft.operator;
    match ft.expected {
        CompiledFactConst::Bytes(word)
            if is_dag_exact_fact_prop(prop) == Flag::Raised
                && op == Comparison::Equal
                && !word.is_empty() =>
        {
            FactAtomClass::Atom(DagAtom::FactExact {
                property: prop,
                words: WordList(Box::new([word])),
            })
        }
        CompiledFactConst::ByteSet(set)
            if is_dag_exact_fact_prop(prop) == Flag::Raised
                && op == Comparison::In
                && !set.is_empty()
                && set.len() <= MAX_FACT_EXACT_WORDS =>
        {
            FactAtomClass::Atom(DagAtom::FactExact {
                property: prop,
                words: WordList(set),
            })
        }
        CompiledFactConst::Number(0)
            if is_dag_zero_fact_prop(prop) == Flag::Raised && op == Comparison::Equal =>
        {
            FactAtomClass::Atom(DagAtom::FactZero(prop))
        }
        CompiledFactConst::Regex(re)
            if matches!(op, Comparison::Matches | Comparison::Excludes)
                && BorrowedTextFact::from(prop).0 == Flag::Raised =>
        {
            FactAtomClass::Atom(DagAtom::FactRegex {
                property: prop,
                regex: *re,
                expect_match: if op == Comparison::Matches {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
            })
        }
        expected @ (CompiledFactConst::Number(_)
        | CompiledFactConst::Bytes(_)
        | CompiledFactConst::ByteSet(_)
        | CompiledFactConst::BytesCi(_)
        | CompiledFactConst::ByteSetCi(_)
        | CompiledFactConst::Regex(_)) => FactAtomClass::VmOnly(CompiledFactTest {
            property: prop,
            operator: op,
            expected,
        }),
    }
}

/// Partition `shape.fact_tests` into `DagAtom`s vs remaining VM-only fact tests, returning updated `shape`.
pub(super) fn extract_fact_atoms(
    mut shape: CompiledShape,
    atoms: &mut Vec<DagAtom>,
) -> CompiledShape {
    let raw = mem::take(&mut shape.fact_tests).into_vec();
    let mut empty_word_facts: FxHashSet<Count> = FxHashSet::with_hasher(FxBuildHasher);
    for (idx, word) in raw.iter().enumerate().flat_map(|(idx, ft)| {
        let slice: &[Box<[u8]>] = match &ft.expected {
            CompiledFactConst::ByteSet(set) => set.as_ref(),
            CompiledFactConst::Number(_)
            | CompiledFactConst::Bytes(_)
            | CompiledFactConst::BytesCi(_)
            | CompiledFactConst::ByteSetCi(_)
            | CompiledFactConst::Regex(_) => &[],
        };
        slice.iter().map(move |word| (idx, word))
    }) {
        if word.is_empty() {
            empty_word_facts.extend([Count(idx)]);
        }
    }
    let mut kept: Vec<CompiledFactTest> = Vec::with_capacity(raw.len());
    let mut not_in_static: Vec<Box<[u8]>> = Vec::with_capacity(raw.len());
    let mut not_in_decoded: Vec<Box<[u8]>> = Vec::with_capacity(raw.len());
    for (idx, ft) in raw.into_iter().enumerate() {
        if ft.operator == Comparison::In
            && matches!(ft.expected, CompiledFactConst::ByteSet(_))
            && empty_word_facts.contains(&Count(idx))
        {
            kept.push(ft);
            continue;
        }
        match classify_fact_atom(ft) {
            FactAtomClass::Atom(atom) => atoms.push(atom),
            FactAtomClass::NotInStaticSingle(word) => not_in_static.push(word.0),
            FactAtomClass::NotInStaticSet(words) => not_in_static.extend(words.0.into_vec()),
            FactAtomClass::NotInDecodedSingle(word) => not_in_decoded.push(word.0),
            FactAtomClass::NotInDecodedSet(words) => not_in_decoded.extend(words.0.into_vec()),
            FactAtomClass::VmOnly(rem) => kept.push(rem),
        }
    }
    if !not_in_static.is_empty() {
        not_in_static.sort_unstable();
        not_in_static.dedup();
        atoms.push(DagAtom::FactNotIn {
            property: SyntaxProperty::StaticName,
            excluded: WordList(not_in_static.into_boxed_slice()),
        });
    }
    if !not_in_decoded.is_empty() {
        not_in_decoded.sort_unstable();
        not_in_decoded.dedup();
        atoms.push(DagAtom::FactNotIn {
            property: SyntaxProperty::StringDecoded,
            excluded: WordList(not_in_decoded.into_boxed_slice()),
        });
    }
    shape.fact_tests = kept.into_boxed_slice();
    shape
}

/// Extract local non-edge `DagAtom`s out of `shape` into `atoms`, returning updated `shape`.
pub(super) fn extract_nested_local_atoms(
    mut shape: CompiledShape,
    atoms: &mut Vec<DagAtom>,
) -> CompiledShape {
    if let [only_tag] = shape.tags.as_ref() {
        atoms.push(DagAtom::Tag(*only_tag));
        shape.tags = Box::new([]);
    }
    if shape.exclude_op_spellings.is_empty()
        && let OpSpellingFilter::OneOf(set) = &shape.op_spellings
        && !set.is_empty()
        && set.len() <= MAX_OP_EXACT_WORDS
        && let OpSpellingFilter::OneOf(owned) =
            mem::replace(&mut shape.op_spellings, OpSpellingFilter::Any)
    {
        atoms.push(DagAtom::OpExact(WordList(owned)));
    }
    if shape.exclude_source_one_of.is_empty()
        && shape.source_one_of.len() == 1
        && shape.source_one_of.first().is_some_and(|first| {
            !first.is_empty()
                && first.len() <= MAX_SOURCE_EXACT_WORDS
                && first.iter().all(|word| !word.is_empty())
        })
        && let Some(first) = mem::take(&mut shape.source_one_of).into_vec().pop()
    {
        atoms.push(DagAtom::SourceExact(WordList(first)));
    } else if shape.source_one_of.is_empty() && !shape.exclude_source_one_of.is_empty() {
        let mut words = mem::take(&mut shape.exclude_source_one_of).into_vec();
        words.sort_unstable();
        words.dedup();
        atoms.push(DagAtom::SourceNotIn(WordList(words.into_boxed_slice())));
    } else {
        // Multi-conjunct or mixed allow+exclude source checks remain VM-only.
    }
    for re in mem::take(&mut shape.matches).into_vec() {
        if let CompiledRegex::StartsWith(prefix) = re {
            atoms.push(DagAtom::SourcePrefix {
                prefix: ByteBox(prefix),
                positive: Flag::Raised,
            });
        } else {
            atoms.push(DagAtom::SourceRegex {
                regex: re,
                expect_match: Flag::Raised,
            });
        }
    }
    for re in mem::take(&mut shape.excludes).into_vec() {
        if let CompiledRegex::StartsWith(prefix) = re {
            atoms.push(DagAtom::SourcePrefix {
                prefix: ByteBox(prefix),
                positive: Flag::Lowered,
            });
        } else {
            atoms.push(DagAtom::SourceRegex {
                regex: re,
                expect_match: Flag::Lowered,
            });
        }
    }
    shape.required_needles = Box::new([]);
    extract_fact_atoms(shape, atoms)
}

/// Extract root-level local `DagAtom`s (including hoisted `scoped_guards`) out of `shape` into `atoms`.
pub(super) fn extract_root_local_atoms(
    shape: CompiledShape,
    scoped_guards: ClauseScopedGuards,
    atoms: &mut Vec<DagAtom>,
) -> CompiledShape {
    if scoped_guards.req != 0 || scoped_guards.forbid != 0 {
        atoms.push(DagAtom::ScopedGuards(scoped_guards));
    }
    extract_nested_local_atoms(shape, atoms)
}

/// Extract pre-strip filter hints for a nested (non-root) `CompiledShape`.
pub(super) fn extract_nested_filter_hints(
    shape: &CompiledShape,
    max_kind: Count,
) -> ShapeFilterHints {
    let first_byte = gates::shape_first_byte_info(shape);
    let required_byte_mask = shape_required_byte_mask(shape);
    let has_shadowed = trie_select::has_positive_semantic_edge(shape, SemanticEdge::Shadowed);
    let child_kind_hint: Box<[KindBits]> = shape
        .edges
        .iter()
        .filter(|ed| {
            classify::pos_seal(ed.seal) == Flag::Raised
                && ed.navigation == Navigation::Child
                && matches!(ed.through, EdgePath::Direct)
                && ed.target.element == MatchElement::Node
                && trie_select::is_narrow_kind_set(&ed.target, max_kind) == Flag::Raised
        })
        .min_by_key(|ed| ed.target.kinds.len())
        .map_or_else(
            || Box::<[KindBits]>::from([]),
            |ed| ed.target.kinds.iter().copied().collect(),
        );
    ShapeFilterHints {
        first_byte,
        required_byte_mask,
        has_shadowed,
        multi_fields: Box::new([]),
        through_fields: Box::new([]),
        child_kind_hint,
        child_kind_atom_idx: NO_CHILD_KIND_ATOM,
        parent_hint_kinds: Box::new([]),
    }
}

/// Extract pre-strip filter hints for a clause root `CompiledShape`.
pub(super) fn extract_root_filter_hints(
    shape: &CompiledShape,
    node_kinds: KindMask,
    max_kind: Count,
) -> ShapeFilterHints {
    let mut hints = extract_nested_filter_hints(shape, max_kind);
    let cap = shape.edges.len();
    let mut multi_fields: Vec<FieldCode> = Vec::with_capacity(cap);
    let mut through_fields: Vec<ThroughFieldEntry> = Vec::with_capacity(cap);
    let mut seen_fields: FxHashSet<FieldCode> = FxHashSet::with_hasher(FxBuildHasher);
    for edge in &shape.edges {
        if let Navigation::Field(field) = edge.navigation
            && seen_fields.insert(field)
        {
            if trie_select_fields::requires_multi_field(shape, field, node_kinds) == Flag::Raised {
                multi_fields.push(field);
            }
            let through =
                trie_select_fields::through_field_allowed_kinds(shape, field, max_kind, node_kinds);
            if !matches!(through, ThroughFieldKinds::Absent) {
                through_fields.push(ThroughFieldEntry {
                    field,
                    kinds: through,
                });
            }
        }
    }
    hints.multi_fields = multi_fields.into_boxed_slice();
    hints.through_fields = through_fields.into_boxed_slice();
    hints.parent_hint_kinds = if let ParentKinds::Edge {
        kinds,
        fully_proven: Flag::Lowered,
    } = trie_select::direct_parent_kinds(shape, max_kind)
    {
        kinds.iter().copied().collect()
    } else {
        Box::new([])
    };
    hints
}
