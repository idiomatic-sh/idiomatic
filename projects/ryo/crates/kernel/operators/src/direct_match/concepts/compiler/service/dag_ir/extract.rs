//! Atom extraction and pre-strip filter hint computation for single-IR `ClauseIr` lowering.

use super::{DagAtom, ScreenPruneHints, ShapeFilterHints};
use crate::direct_match::concepts::compiler::service::trie_select::fields::ThroughFieldKinds;
use crate::direct_match::concepts::compiler::service::{classify, gates, trie_select};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledRegex, LineExact,
    OpSpellingFilter, RequiredNeedle, SlotTarget,
};
use crate::direct_match::schema::ClauseScopedGuards;
use crate::direct_match::schema::internal::{self, CompiledShape};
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
            .is_some_and(|first| !first.is_empty() && first.len() <= 16);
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

/// Compute the 256-bit mask of bytes present in every alternative of a required needle group.
fn shape_required_byte_mask(shape: &CompiledShape) -> [u64; 4] {
    let mut required = [0_u64; 4];
    for RequiredNeedle::AnyOf(alts) in &shape.required_needles {
        if alts.is_empty() {
            continue;
        }
        let mut common = [u64::MAX; 4];
        for alt in alts {
            let bytes = alt.as_ref();
            if bytes.is_empty() {
                common = [0_u64; 4];
                break;
            }
            let mut alt_mask = [0_u64; 4];
            for &byte in bytes {
                if let Some(word) = alt_mask.get_mut(usize::from(byte >> 6_u8)) {
                    *word |= 1_u64 << (byte & 63_u8);
                }
            }
            for (dst, src) in common.iter_mut().zip(alt_mask) {
                *dst &= src;
            }
            if common == [0_u64; 4] {
                break;
            }
        }
        for (dst, src) in required.iter_mut().zip(common) {
            *dst |= src;
        }
    }
    required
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
            internal::is_borrowed_text_fact(ft.property) == Flag::Raised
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

/// Classification outcome for a single `CompiledFactTest` during `extract_fact_atoms`.
enum FactAtomClass {
    /// Exact positive set, zero check, or borrowed regex atom.
    Atom(DagAtom),
    /// Excluded `StaticName` byte words to union into one `FactNotIn`.
    NotInStaticName(Vec<Box<[u8]>>),
    /// Excluded `StringDecoded` byte words to union into one `FactNotIn`.
    NotInStringDecoded(Vec<Box<[u8]>>),
    /// Genuinely VM-only fact test retained on `vm_shape`.
    VmOnly(CompiledFactTest),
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
                words: Box::new([word]),
            })
        }
        CompiledFactConst::ByteSet(set)
            if is_dag_exact_fact_prop(prop) == Flag::Raised
                && op == Comparison::In
                && !set.is_empty()
                && set.len() <= 64
                && set.iter().all(|word| !word.is_empty()) =>
        {
            FactAtomClass::Atom(DagAtom::FactExact {
                property: prop,
                words: set,
            })
        }
        CompiledFactConst::Number(0)
            if is_dag_zero_fact_prop(prop) == Flag::Raised && op == Comparison::Equal =>
        {
            FactAtomClass::Atom(DagAtom::FactZero(prop))
        }
        CompiledFactConst::Regex(re)
            if matches!(op, Comparison::Matches | Comparison::Excludes)
                && internal::is_borrowed_text_fact(prop) == Flag::Raised =>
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

/// Classify a single `CompiledFactTest` into a `DagAtom`, a `NotIn` union contribution, or VM-only.
fn classify_fact_atom(ft: CompiledFactTest) -> FactAtomClass {
    let is_not_in_prop = matches!(
        ft.property,
        SyntaxProperty::StaticName | SyntaxProperty::StringDecoded
    );
    if is_not_in_prop {
        match (ft.operator, ft.expected) {
            (Comparison::NotIn, CompiledFactConst::ByteSet(set)) if !set.is_empty() => {
                let words = set.into_vec();
                return if ft.property == SyntaxProperty::StaticName {
                    FactAtomClass::NotInStaticName(words)
                } else {
                    FactAtomClass::NotInStringDecoded(words)
                };
            }
            (Comparison::Unequal, CompiledFactConst::Bytes(word)) => {
                let words = vec![word];
                return if ft.property == SyntaxProperty::StaticName {
                    FactAtomClass::NotInStaticName(words)
                } else {
                    FactAtomClass::NotInStringDecoded(words)
                };
            }
            (operator, expected) => {
                return classify_non_not_in_fact(CompiledFactTest {
                    property: ft.property,
                    operator,
                    expected,
                });
            }
        }
    }
    classify_non_not_in_fact(ft)
}

/// Partition `shape.fact_tests` into `DagAtom`s vs remaining VM-only fact tests.
fn extract_fact_atoms(shape: &mut CompiledShape, atoms: &mut Vec<DagAtom>) {
    let raw = mem::take(&mut shape.fact_tests).into_vec();
    let mut kept: Vec<CompiledFactTest> = Vec::new();
    let mut not_in_static: Vec<Box<[u8]>> = Vec::new();
    let mut not_in_decoded: Vec<Box<[u8]>> = Vec::new();
    for ft in raw {
        match classify_fact_atom(ft) {
            FactAtomClass::Atom(atom) => atoms.push(atom),
            FactAtomClass::NotInStaticName(words) => not_in_static.extend(words),
            FactAtomClass::NotInStringDecoded(words) => not_in_decoded.extend(words),
            FactAtomClass::VmOnly(rem) => kept.push(rem),
        }
    }
    if !not_in_static.is_empty() {
        not_in_static.sort_unstable();
        not_in_static.dedup();
        atoms.push(DagAtom::FactNotIn {
            property: SyntaxProperty::StaticName,
            excluded: not_in_static.into_boxed_slice(),
        });
    }
    if !not_in_decoded.is_empty() {
        not_in_decoded.sort_unstable();
        not_in_decoded.dedup();
        atoms.push(DagAtom::FactNotIn {
            property: SyntaxProperty::StringDecoded,
            excluded: not_in_decoded.into_boxed_slice(),
        });
    }
    shape.fact_tests = kept.into_boxed_slice();
}

/// Extract local non-edge `DagAtom`s out of `shape` into `atoms`, leaving only VM-only checks on `shape`.
pub(super) fn extract_local_atoms(
    shape: &mut CompiledShape,
    is_root: Flag,
    scoped_guards: ClauseScopedGuards,
    atoms: &mut Vec<DagAtom>,
) {
    if is_root == Flag::Raised && (scoped_guards.req != 0 || scoped_guards.forbid != 0) {
        atoms.push(DagAtom::ScopedGuards(scoped_guards));
    }
    if let [only_tag] = shape.tags.as_ref() {
        atoms.push(DagAtom::Tag(*only_tag));
        shape.tags = Box::new([]);
    }
    if shape.exclude_op_spellings.is_empty()
        && let OpSpellingFilter::OneOf(set) = &shape.op_spellings
        && !set.is_empty()
        && set.len() <= 8
        && let OpSpellingFilter::OneOf(owned) =
            mem::replace(&mut shape.op_spellings, OpSpellingFilter::Any)
    {
        atoms.push(DagAtom::OpExact(owned));
    }
    if shape.exclude_source_one_of.is_empty()
        && shape.source_one_of.len() == 1
        && shape.source_one_of.first().is_some_and(|first| {
            !first.is_empty() && first.len() <= 64 && first.iter().all(|word| !word.is_empty())
        })
        && let Some(first) = mem::take(&mut shape.source_one_of).into_vec().pop()
    {
        atoms.push(DagAtom::SourceExact(first));
    } else if shape.source_one_of.is_empty() && !shape.exclude_source_one_of.is_empty() {
        let mut words = mem::take(&mut shape.exclude_source_one_of).into_vec();
        words.sort_unstable();
        words.dedup();
        atoms.push(DagAtom::SourceNotIn(words.into_boxed_slice()));
    } else {
        // Multi-conjunct or mixed allow+exclude source checks remain VM-only.
    }
    for re in mem::take(&mut shape.matches).into_vec() {
        if let CompiledRegex::StartsWith(prefix) = re {
            atoms.push(DagAtom::SourcePrefix {
                prefix,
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
                prefix,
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
    extract_fact_atoms(shape, atoms);
}

/// Extract pre-strip filter hints from `shape` before removing `DagAtom`s and `dag_fields`.
pub(super) fn extract_filter_hints(
    shape: &CompiledShape,
    is_root: Flag,
    node_kinds: KindMask,
    max_kind: Count,
) -> ShapeFilterHints {
    let first_byte = gates::shape_first_byte_info(shape);
    let required_byte_mask = shape_required_byte_mask(shape);
    let has_shadowed = trie_select::has_positive_semantic_edge(shape, SemanticEdge::Shadowed);
    let mut multi_fields: Vec<FieldCode> = Vec::new();
    let mut through_fields: Vec<(FieldCode, ThroughFieldKinds)> = Vec::new();
    if is_root == Flag::Raised {
        let mut seen_fields: Vec<FieldCode> = Vec::new();
        for edge in &shape.edges {
            if let Navigation::Field(field) = edge.navigation
                && !seen_fields.contains(&field)
            {
                seen_fields.push(field);
                if trie_select::fields::requires_multi_field(shape, field, node_kinds)
                    == Flag::Raised
                {
                    multi_fields.push(field);
                }
                let through = trie_select::fields::through_field_allowed_kinds(
                    shape, field, max_kind, node_kinds,
                );
                if !matches!(through, ThroughFieldKinds::Absent) {
                    through_fields.push((field, through));
                }
            }
        }
    }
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
        .map_or_else(|| Box::<[KindBits]>::from([]), |ed| ed.target.kinds.clone());
    let parent_hint_kinds: Box<[KindBits]> = if is_root == Flag::Raised
        && let crate::direct_match::concepts::compiler::types::ParentKinds::Edge {
            kinds,
            fully_proven: Flag::Lowered,
            ..
        } = trie_select::direct_parent_kinds(shape, max_kind)
    {
        kinds.into()
    } else {
        Box::new([])
    };
    ShapeFilterHints {
        first_byte,
        required_byte_mask,
        has_shadowed,
        multi_fields: multi_fields.into_boxed_slice(),
        through_fields: through_fields.into_boxed_slice(),
        child_kind_hint,
        child_kind_atom_idx: u8::MAX,
        parent_hint_kinds,
    }
}
