//! Pre-indexed vocabulary lookups and single-pass bottom-up tree facts for root inversion.

use super::super::types::WordKey;
use super::invert_selectivity;
use crate::pattern_plan::concepts::lowerer_invert::types::{
    FactsStep, GrammarIndexNeed, InvertEdgeFacts, InvertNodeFacts, InvertNodeShape, InvertPresence,
    InvertRootStatus, InvertTreeFacts, InvertVocabIndex, NarrowFieldDepth, ParentLink,
    SelectiveConditionSlots, UpwardStepKind,
};
use crate::pattern_plan::types::{
    BoundWrapperBranch, BoundWrapperField, CaptureMode, EdgeKey, EdgePath, LineSpatialFilter,
    MatchCondition, MatchElement, Navigation, Seal, StructuralEdge, StructuralMatch,
    StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{
    FieldMultiplicity, KindBits, KindVocabulary, MultiValuedFields,
};
use ryo_relations::table::types::Count;

/// Initial unpopulated edge facts slot resized into `InvertTreeFacts::edges`.
const BLANK_EDGE_FACTS: InvertEdgeFacts = InvertEdgeFacts {
    target_id: Count(0),
    multi_fanout: InvertPresence::No,
    unbounded_export: InvertPresence::No,
    upward_kind: UpwardStepKind::Ineligible,
};

/// Build pre-indexed vocabulary lookup tables once per candidate clause.
pub(super) fn build_vocab_index(
    vocabulary: &KindVocabulary,
    node_count: Count,
    grammar_need: GrammarIndexNeed,
) -> InvertVocabIndex {
    let mut root_names: FxHashSet<WordKey<'_>> =
        FxHashSet::with_capacity_and_hasher(vocabulary.roots.len(), FxBuildHasher);
    root_names.extend(vocabulary.roots.iter().map(|word| WordKey(word.as_ref())));
    let mut root_kinds = FxHashSet::with_capacity_and_hasher(vocabulary.roots.len(), FxBuildHasher);
    if !root_names.is_empty() {
        for (idx, word) in vocabulary
            .kinds
            .iter()
            .take(usize::from(node_count))
            .enumerate()
        {
            if root_names.contains(&WordKey(word.as_ref()))
                && let Ok(code) = u16::try_from(idx)
            {
                root_kinds.extend([KindBits::from(code)]);
            }
        }
    }
    let mut declared_grammar = FxHashSet::with_hasher(FxBuildHasher);
    let mut self_recursive_grammar = FxHashSet::with_hasher(FxBuildHasher);
    if grammar_need == GrammarIndexNeed::AncestorAcyclicity {
        declared_grammar.reserve(vocabulary.grammar.len());
        declared_grammar.extend(
            vocabulary
                .grammar
                .iter()
                .map(|entry| KindBits::from(entry.root)),
        );
        self_recursive_grammar.extend(vocabulary.grammar.iter().flat_map(|entry| {
            let root = entry.root;
            entry
                .descendants
                .iter()
                .filter(move |&&desc| desc == root)
                .map(|&desc| KindBits::from(desc))
        }));
    }
    InvertVocabIndex {
        root_kinds,
        declared_grammar,
        self_recursive_grammar,
    }
}

/// Classify whether `shape` matches exclusively grammar AST nodes with explicit non-empty kinds.
pub(super) fn check_pure_node(shape: &StructuralMatch, node_count: Count) -> InvertNodeShape {
    if shape.line_spatial != LineSpatialFilter::Any || shape.kinds.is_empty() {
        return InvertNodeShape::Other;
    }
    match shape.element {
        MatchElement::Node => InvertNodeShape::PureNode,
        MatchElement::Element => {
            let boundary = usize::from(node_count);
            if shape
                .kinds
                .iter()
                .all(|kind| usize::from(u16::from(*kind)) < boundary)
            {
                InvertNodeShape::PureNode
            } else {
                InvertNodeShape::Other
            }
        }
        MatchElement::Token | MatchElement::File | MatchElement::Line => InvertNodeShape::Other,
    }
}

/// Classify whether every kind in `kinds` belongs to `vocab.root_kinds`.
pub(super) fn check_grammar_root(kinds: &[KindBits], vocab: &InvertVocabIndex) -> InvertRootStatus {
    if !kinds.is_empty()
        && !vocab.root_kinds.is_empty()
        && kinds.iter().all(|kind| vocab.root_kinds.contains(kind))
    {
        InvertRootStatus::GrammarRoot
    } else {
        InvertRootStatus::NonRoot
    }
}

/// Seed an initial `InvertNodeFacts` record before kind and test checks refine it.
fn seed_node_facts(
    shape: &StructuralMatch,
    edge_start: Count,
    vocab: &InvertVocabIndex,
    selective_slots: &SelectiveConditionSlots,
) -> InvertNodeFacts {
    let pure_node = if shape.line_spatial == LineSpatialFilter::Any
        && !shape.kinds.is_empty()
        && matches!(shape.element, MatchElement::Node | MatchElement::Element)
    {
        InvertNodeShape::PureNode
    } else {
        InvertNodeShape::Other
    };
    let grammar_root = if !shape.kinds.is_empty() && !vocab.root_kinds.is_empty() {
        InvertRootStatus::GrammarRoot
    } else {
        InvertRootStatus::NonRoot
    };
    let direct_cap = if matches!(
        shape.capture,
        CaptureMode::Project | CaptureMode::Operand(_)
    ) {
        InvertPresence::Yes
    } else {
        InvertPresence::No
    };
    let cond_narrow = invert_selectivity::shape_condition_selectivity(shape, selective_slots);
    let initial_depth = match cond_narrow {
        InvertPresence::Yes => NarrowFieldDepth::SelfNode,
        InvertPresence::No => NarrowFieldDepth::None,
    };
    InvertNodeFacts {
        edge_start,
        pure_node,
        grammar_root,
        narrow_self: cond_narrow,
        narrow_field_depth: initial_depth,
        narrow_single_field_depth: initial_depth,
        narrow_leaf: cond_narrow,
        exports: direct_cap,
        any_user_cap: direct_cap,
        unbounded: InvertPresence::No,
        has_descendant: InvertPresence::No,
        has_range_sibling: InvertPresence::No,
        has_fan_out: InvertPresence::No,
        has_multi_fan_out: InvertPresence::No,
    }
}

/// Finalize one per-edge summary from its completed child node in O(1).
fn finalize_edge_facts(
    child: InvertNodeFacts,
    mut ef: InvertEdgeFacts,
    edge: &StructuralEdge,
    vocab: &InvertVocabIndex,
    multi_valued_fields: MultiValuedFields,
) -> InvertEdgeFacts {
    let direct_multi = match &edge.through {
        EdgePath::Through(wrapper) => {
            multi_valued_fields[wrapper.field] == FieldMultiplicity::Multiple
        }
        EdgePath::Direct | EdgePath::Outside(_) | EdgePath::ThroughAny(_) => false,
    };
    if direct_multi
        || matches!(
            edge.navigation,
            Navigation::Descendant
                | Navigation::Child
                | Navigation::After
                | Navigation::Before
                | Navigation::Ancestor
        )
        || matches!(
            edge.navigation,
            Navigation::Field(field)
                if multi_valued_fields[field] == FieldMultiplicity::Multiple
        )
    {
        ef.multi_fanout = InvertPresence::Yes;
    }
    if edge.key == EdgeKey::Unkeyed
        && matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
        && child.exports == InvertPresence::Yes
        && (ef.multi_fanout == InvertPresence::Yes || child.unbounded == InvertPresence::Yes)
    {
        ef.unbounded_export = InvertPresence::Yes;
    }
    let seal_ok = matches!(edge.seal, Seal::Exists)
        || (matches!(edge.seal, Seal::First | Seal::Last)
            && child.any_user_cap == InvertPresence::No);
    if edge.through == EdgePath::Direct
        && edge.key == EdgeKey::Unkeyed
        && child.pure_node == InvertNodeShape::PureNode
        && seal_ok
    {
        ef.upward_kind = match edge.navigation {
            Navigation::Parent => UpwardStepKind::Parent,
            Navigation::Ancestor => {
                let declared_grammar: &FxHashSet<_> = &vocab.declared_grammar;
                let self_recursive_grammar: &FxHashSet<_> = &vocab.self_recursive_grammar;
                let root_kinds: &FxHashSet<_> = &vocab.root_kinds;
                match edge.target.kinds.as_slice() {
                    [single]
                        if (declared_grammar.contains(single)
                            && !self_recursive_grammar.contains(single))
                            || (!declared_grammar.contains(single)
                                && root_kinds.contains(single)) =>
                    {
                        UpwardStepKind::Ancestor
                    }
                    _ => UpwardStepKind::Ineligible,
                }
            }
            Navigation::Field(_)
            | Navigation::Child
            | Navigation::Descendant
            | Navigation::Nearest
            | Navigation::After
            | Navigation::Before
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Leading
            | Navigation::Next
            | Navigation::Declaration
            | Navigation::Shadowed => UpwardStepKind::Ineligible,
        };
    }
    ef
}

/// Fold a completed child node and finalized edge into its parent `InvertNodeFacts` in O(1).
fn fold_parent_facts(
    mut dst: InvertNodeFacts,
    child: InvertNodeFacts,
    ef: InvertEdgeFacts,
    edge: &StructuralEdge,
) -> InvertNodeFacts {
    if child.any_user_cap == InvertPresence::Yes {
        dst.any_user_cap = InvertPresence::Yes;
    }
    if !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
        && child.exports == InvertPresence::Yes
    {
        dst.exports = InvertPresence::Yes;
    }
    if edge.seal != Seal::Absent
        && (child.unbounded == InvertPresence::Yes
            || (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
                && ef.multi_fanout == InvertPresence::Yes
                && child.exports == InvertPresence::Yes))
    {
        dst.unbounded = InvertPresence::Yes;
    }
    if edge.navigation == Navigation::Descendant || child.has_descendant == InvertPresence::Yes {
        dst.has_descendant = InvertPresence::Yes;
    }
    if matches!(edge.navigation, Navigation::After | Navigation::Before)
        || child.has_range_sibling == InvertPresence::Yes
    {
        dst.has_range_sibling = InvertPresence::Yes;
    }
    if matches!(
        edge.navigation,
        Navigation::Child
            | Navigation::Field(_)
            | Navigation::Descendant
            | Navigation::After
            | Navigation::Before
            | Navigation::Declaration
            | Navigation::Shadowed
            | Navigation::Ancestor
            | Navigation::Nearest
    ) && !(matches!(edge.seal, Seal::Count(_) | Seal::MoreThan(_))
        && edge.target.kinds.is_empty()
        && edge.target.tests.is_empty()
        && edge.target.edges.is_empty())
    {
        dst.has_fan_out = InvertPresence::Yes;
        if ef.multi_fanout == InvertPresence::Yes
            && matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
        {
            dst.has_multi_fan_out = InvertPresence::Yes;
        }
    }
    if edge.through == EdgePath::Direct
        && matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
    {
        match edge.navigation {
            Navigation::Field(_) => {
                let stepped = invert_selectivity::step_field_depth(child.narrow_field_depth);
                dst.narrow_field_depth =
                    invert_selectivity::tighter_field_depth(dst.narrow_field_depth, stepped);
                if stepped != NarrowFieldDepth::None {
                    dst.narrow_leaf = InvertPresence::Yes;
                }
                if ef.multi_fanout == InvertPresence::No {
                    let single_stepped =
                        invert_selectivity::step_field_depth(child.narrow_single_field_depth);
                    dst.narrow_single_field_depth = invert_selectivity::tighter_field_depth(
                        dst.narrow_single_field_depth,
                        single_stepped,
                    );
                }
            }
            Navigation::Child
                if child.narrow_self == InvertPresence::Yes
                    || child.narrow_field_depth == NarrowFieldDepth::Field1 =>
            {
                dst.narrow_leaf = InvertPresence::Yes;
            }
            Navigation::Child
            | Navigation::Descendant
            | Navigation::Nearest
            | Navigation::Parent
            | Navigation::Ancestor
            | Navigation::After
            | Navigation::Before
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Leading
            | Navigation::Next
            | Navigation::Declaration
            | Navigation::Shadowed => {}
        }
    }
    dst
}

/// Apply one kind check to `InvertNodeFacts` in O(1).
fn check_kind_facts(
    mut entry: InvertNodeFacts,
    element: MatchElement,
    kind: KindBits,
    node_count: Count,
    vocab: &InvertVocabIndex,
) -> InvertNodeFacts {
    if element == MatchElement::Element && usize::from(u16::from(kind)) >= usize::from(node_count) {
        entry.pure_node = InvertNodeShape::Other;
    }
    let root_kinds: &FxHashSet<_> = &vocab.root_kinds;
    if !root_kinds.contains(&kind) {
        entry.grammar_root = InvertRootStatus::NonRoot;
    }
    entry
}

/// Apply one local `StructuralTest` to `InvertNodeFacts` in O(1).
fn check_test_facts(mut entry: InvertNodeFacts, test: &StructuralTest) -> InvertNodeFacts {
    if matches!(test, StructuralTest::Capture(_)) {
        entry.unbounded = InvertPresence::Yes;
    }
    if invert_selectivity::is_selective_test(test) == InvertPresence::Yes {
        entry.narrow_self = InvertPresence::Yes;
        entry.narrow_field_depth = NarrowFieldDepth::SelfNode;
        entry.narrow_single_field_depth = NarrowFieldDepth::SelfNode;
        entry.narrow_leaf = InvertPresence::Yes;
    }
    entry
}

/// Refine an `InvertEdgeFacts` entry with one `ThroughAny` wrapper branch.
fn check_branch_facts(
    mut ef: InvertEdgeFacts,
    branch: &BoundWrapperBranch,
    multi_valued_fields: MultiValuedFields,
) -> InvertEdgeFacts {
    if matches!(branch.field, BoundWrapperField::Any)
        || matches!(
            branch.field,
            BoundWrapperField::Field(field)
                if multi_valued_fields[field] == FieldMultiplicity::Multiple
        )
    {
        ef.multi_fanout = InvertPresence::Yes;
    }
    ef
}

/// Schedule child, branch, test, and kind worklist items for one entered shape.
pub(super) fn push_enter_steps<'a>(
    stack: &mut Vec<FactsStep<'a>>,
    shape: &'a StructuralMatch,
    node_id: Count,
    edge_start: Count,
    parent: ParentLink<'a>,
) {
    stack.push(FactsStep::Leave { node_id, parent });
    if let ParentLink::Child {
        edge_slot, edge, ..
    } = parent
        && let EdgePath::ThroughAny(branches) = &edge.through
    {
        stack.extend(
            branches
                .iter()
                .map(|branch| FactsStep::BranchCheck { edge_slot, branch }),
        );
    }
    stack.extend(
        shape
            .edges
            .iter()
            .enumerate()
            .rev()
            .map(|(idx, edge)| FactsStep::Enter {
                shape: &edge.target,
                parent: ParentLink::Child {
                    parent_id: node_id,
                    edge_slot: Count(edge_start.0 + idx),
                    edge,
                },
            }),
    );
    stack.extend(
        shape
            .tests
            .iter()
            .map(|test| FactsStep::TestCheck { node_id, test })
            .chain(shape.kinds.iter().map(|&kind| FactsStep::KindCheck {
                node_id,
                element: shape.element,
                kind,
            })),
    );
}

/// Build single-pass O(S + T + B) bottom-up tree facts for `root`.
pub(super) fn build_tree_facts(
    root: &StructuralMatch,
    conditions: &[MatchCondition],
    node_count: Count,
    vocab: &InvertVocabIndex,
    multi_valued_fields: MultiValuedFields,
) -> InvertTreeFacts {
    let selective_slots = invert_selectivity::index_selective_condition_slots(conditions);
    let mut nodes = Vec::with_capacity(16);
    let mut edges = Vec::with_capacity(16);
    let mut stack = Vec::with_capacity(32);
    stack.push(FactsStep::Enter {
        shape: root,
        parent: ParentLink::Root,
    });
    while let Some(step) = stack.pop() {
        match step {
            FactsStep::Enter { shape, parent } => {
                let node_id = Count(nodes.len());
                let edge_start = Count(edges.len());
                edges.resize(edge_start.0 + shape.edges.len(), BLANK_EDGE_FACTS);
                nodes.push(seed_node_facts(shape, edge_start, vocab, &selective_slots));
                push_enter_steps(&mut stack, shape, node_id, edge_start, parent);
            }
            FactsStep::KindCheck {
                node_id,
                element,
                kind,
            } => {
                if let Some(entry) = nodes.get_mut(node_id.0) {
                    *entry = check_kind_facts(*entry, element, kind, node_count, vocab);
                }
            }
            FactsStep::TestCheck { node_id, test } => {
                if let Some(entry) = nodes.get_mut(node_id.0) {
                    *entry = check_test_facts(*entry, test);
                }
            }
            FactsStep::BranchCheck { edge_slot, branch } => {
                if let Some(ef) = edges.get_mut(edge_slot.0) {
                    *ef = check_branch_facts(*ef, branch, multi_valued_fields);
                }
            }
            FactsStep::Leave { node_id, parent } => {
                if let ParentLink::Child {
                    parent_id,
                    edge_slot,
                    edge,
                } = parent
                    && let (Some(child), Some(mut ef), Some(dst)) = (
                        nodes.get(node_id.0).copied(),
                        edges.get(edge_slot.0).copied(),
                        nodes.get(parent_id.0).copied(),
                    )
                {
                    ef.target_id = node_id;
                    let final_ef = finalize_edge_facts(child, ef, edge, vocab, multi_valued_fields);
                    if let Some(slot) = edges.get_mut(edge_slot.0) {
                        *slot = final_ef;
                    }
                    if let Some(slot) = nodes.get_mut(parent_id.0) {
                        *slot = fold_parent_facts(dst, child, final_ef, edge);
                    }
                }
            }
        }
    }
    InvertTreeFacts { nodes, edges }
}
