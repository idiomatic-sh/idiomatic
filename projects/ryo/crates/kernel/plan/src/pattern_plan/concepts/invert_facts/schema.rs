//! Pre-indexed vocabulary lookups and single-pass bottom-up tree facts for root inversion.

pub(in crate::pattern_plan) mod selectivity;

pub(in crate::pattern_plan) use self::selectivity::{DirectCaptureSlot, JoinTestSlot};
use self::selectivity::{
    NarrowFieldDepth, SelectiveConditionSlots, SelectiveTestCheck, SteppedFieldDepth,
    TighterFieldDepth,
};
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchCondition, MatchElement, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest, WrapperBranch, WrapperField,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::KindBits;
use ryo_relations::description::types::{FieldMultiplicity, KindVocabulary, MultiValuedFields};
use ryo_table::table::types::Count;
use std::ops::ControlFlow;

/// Whether a shape matches exclusively grammar AST nodes with explicit non-empty kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum InvertNodeShape {
    /// Non-empty AST node kind set without line-spatial filters.
    PureNode,
    /// Token, file, line, wildcard, or mixed shape.
    Other,
}

/// Whether every kind on a shape belongs to the provider's file-root grammar productions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum InvertRootStatus {
    /// All kinds are declared grammar roots.
    GrammarRoot,
    /// At least one kind is not a declared grammar root.
    NonRoot,
}

/// Eligibility classification for one upward root edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum UpwardStepKind {
    /// Direct unique immediate parent edge.
    Parent,
    /// Direct self-acyclic ancestor edge.
    Ancestor,
    /// Edge cannot be soundly inverted.
    Ineligible,
}

/// Closed presence marker for precomputed tree inversion facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum InvertPresence {
    /// Property holds.
    Yes,
    /// Property does not hold.
    No,
}

/// Named kind-word lookup key for indexing vocabulary kinds without bare string map keys.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct KindSpellingKey<'a>(&'a str);

/// Directed `(ancestor, descendant)` grammar reachability pair for O(1) acyclicity lookups.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::pattern_plan) struct KindReachPair {
    /// Enclosing production kind.
    ancestor: KindBits,
    /// Reachable proper descendant kind.
    descendant: KindBits,
}

/// Pre-indexed vocabulary lookup tables built once per candidate clause.
pub(in crate::pattern_plan) struct InvertVocabIndex {
    /// Vocabulary kind codes corresponding to `vocabulary.roots`.
    pub(in crate::pattern_plan) root_kinds: FxHashSet<KindBits>,
    /// Production kind codes that have an explicit `GrammarClosure` declaration.
    pub(in crate::pattern_plan) declared_grammar: FxHashSet<KindBits>,
    /// Flat set of `(ancestor, descendant)` reachability pairs.
    pub(in crate::pattern_plan) descendant_pairs: FxHashSet<KindReachPair>,
}

impl From<&KindVocabulary> for InvertVocabIndex {
    fn from(vocabulary: &KindVocabulary) -> Self {
        let mut kind_by_word: FxHashMap<KindSpellingKey<'_>, KindBits> =
            FxHashMap::with_hasher(FxBuildHasher);
        for (idx, word) in vocabulary.kinds.iter().enumerate() {
            if let Ok(code) = u16::try_from(idx) {
                kind_by_word.extend([(KindSpellingKey(word.as_ref()), KindBits::from(code))]);
            }
        }
        let mut root_kinds = FxHashSet::with_hasher(FxBuildHasher);
        root_kinds.extend(
            vocabulary
                .roots
                .iter()
                .filter_map(|word| kind_by_word.get(&KindSpellingKey(word.as_ref())).copied()),
        );
        let mut declared_grammar = FxHashSet::with_hasher(FxBuildHasher);
        let mut descendant_pairs = FxHashSet::with_hasher(FxBuildHasher);
        declared_grammar.extend(
            vocabulary
                .grammar
                .iter()
                .map(|entry| KindBits::from(entry.root)),
        );
        descendant_pairs.extend(vocabulary.grammar.iter().flat_map(|entry| {
            let ancestor = KindBits::from(entry.root);
            entry.descendants.iter().map(move |&desc| KindReachPair {
                ancestor,
                descendant: KindBits::from(desc),
            })
        }));
        Self {
            root_kinds,
            declared_grammar,
            descendant_pairs,
        }
    }
}

/// Pure AST-node shape classification for one `StructuralMatch`.
pub(in crate::pattern_plan) struct PureNodeCheck(pub(in crate::pattern_plan) InvertNodeShape);

impl From<(&StructuralMatch, Count)> for PureNodeCheck {
    fn from((shape, node_count): (&StructuralMatch, Count)) -> Self {
        if shape.line_spatial != LineSpatialFilter::Any || shape.kinds.is_empty() {
            return Self(InvertNodeShape::Other);
        }
        let class = match shape.element {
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
        };
        Self(class)
    }
}

/// Grammar-root classification for a kind list under `InvertVocabIndex`.
pub(in crate::pattern_plan) struct GrammarRootCheck(pub(in crate::pattern_plan) InvertRootStatus);

impl From<(&[KindBits], &InvertVocabIndex)> for GrammarRootCheck {
    fn from((kinds, vocab): (&[KindBits], &InvertVocabIndex)) -> Self {
        let status = if !kinds.is_empty()
            && !vocab.root_kinds.is_empty()
            && kinds.iter().all(|kind| vocab.root_kinds.contains(kind))
        {
            InvertRootStatus::GrammarRoot
        } else {
            InvertRootStatus::NonRoot
        };
        Self(status)
    }
}

/// Precomputed bottom-up and local facts for one node in a `StructuralMatch` tree.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct InvertNodeFacts {
    /// Starting offset of this node's outgoing edges inside `InvertTreeFacts::edges`.
    pub(in crate::pattern_plan) edge_start: Count,
    /// Whether this node is a pure AST node shape with non-empty explicit kinds.
    pub(in crate::pattern_plan) pure_node: InvertNodeShape,
    /// Whether every kind on this node is a declared grammar root.
    pub(in crate::pattern_plan) grammar_root: InvertRootStatus,
    /// Whether this node's own tests or clause conditions include a positive selective filter.
    pub(in crate::pattern_plan) narrow_self: InvertPresence,
    /// Tightest positive selective filter depth across self or direct positive `Field` hops (<= 2).
    pub(in crate::pattern_plan) narrow_field_depth: NarrowFieldDepth,
    /// Tightest positive selective filter depth across self or direct single-valued positive `Field` hops (<= 2).
    pub(in crate::pattern_plan) narrow_single_field_depth: NarrowFieldDepth,
    /// Whether this node is a narrow leaf (selective on self, direct positive `Field` <= 2, or direct positive `Child`).
    pub(in crate::pattern_plan) narrow_leaf: InvertPresence,
    /// Whether this node or any non-`Absent`/non-zero-count descendant exports a capture.
    pub(in crate::pattern_plan) exports: InvertPresence,
    /// Whether this node or any descendant binds a user capture (`Project` or `Operand`).
    pub(in crate::pattern_plan) any_user_cap: InvertPresence,
    /// Whether this node can emit multiple rows per matched element.
    pub(in crate::pattern_plan) unbounded: InvertPresence,
    /// Whether any edge in this subtree navigates `Navigation::Descendant`.
    pub(in crate::pattern_plan) has_descendant: InvertPresence,
    /// Whether any edge in this subtree navigates `Navigation::After | Navigation::Before`.
    pub(in crate::pattern_plan) has_range_sibling: InvertPresence,
    /// Whether this node has a non-trivial fan-out edge.
    pub(in crate::pattern_plan) has_fan_out: InvertPresence,
    /// Whether this node has a non-trivial multi-fanout edge.
    pub(in crate::pattern_plan) has_multi_fan_out: InvertPresence,
}

/// Precomputed per-edge summary entry aligned with `InvertTreeFacts::edges`.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct InvertEdgeFacts {
    /// Preorder node identifier of this edge's target shape.
    pub(in crate::pattern_plan) target_id: Count,
    /// Whether this edge can yield multiple candidate elements per owner.
    pub(in crate::pattern_plan) multi_fanout: InvertPresence,
    /// Whether this edge is an unkeyed unbounded exporting axis under `DescendantScans`.
    pub(in crate::pattern_plan) unbounded_export: InvertPresence,
    /// Upward eligibility classification for this edge.
    pub(in crate::pattern_plan) upward_kind: UpwardStepKind,
}

/// Parent link carried on a bottom-up `Leave` frame to fold child facts in O(1).
#[derive(Clone, Copy)]
enum ParentLink<'a> {
    /// Topmost root node has no parent.
    Root,
    /// Child reached from `parent_id` via `edge` at flat `edge_slot`.
    Child {
        /// Preorder identifier of the parent node.
        parent_id: Count,
        /// Flat index into `InvertTreeFacts::edges`.
        edge_slot: Count,
        /// Outgoing edge linking parent to this child.
        edge: &'a StructuralEdge,
    },
}

/// Flat worklist item for O(S + T + B) iterative `InvertTreeFacts` construction.
enum FactsStep<'a> {
    /// Enter `shape`, assign its preorder identifier, and schedule tests, kinds, and children.
    Enter {
        /// Borrowed shape being entered.
        shape: &'a StructuralMatch,
        /// Parent link used when folding this node's summary back up.
        parent: ParentLink<'a>,
    },
    /// Inspect one kind code on `node_id` to refine `pure_node` and `grammar_root`.
    KindCheck {
        /// Owning node identifier.
        node_id: Count,
        /// Shape element category.
        element: MatchElement,
        /// Kind code being checked.
        kind: KindBits,
    },
    /// Inspect one local `StructuralTest` on `node_id`.
    TestCheck {
        /// Owning node identifier.
        node_id: Count,
        /// Local structural test.
        test: &'a StructuralTest,
    },
    /// Inspect one `ThroughAny` wrapper branch on `edge_slot`.
    BranchCheck {
        /// Owning edge slot in `InvertTreeFacts::edges`.
        edge_slot: Count,
        /// Wrapper branch being inspected.
        branch: &'a WrapperBranch,
    },
    /// Fold completed `node_id` into its parent in O(1).
    Leave {
        /// Preorder identifier of the completed node.
        node_id: Count,
        /// Parent link receiving this child's summary.
        parent: ParentLink<'a>,
    },
}

/// Single-pass O(S + T + B) bottom-up summary of a `StructuralMatch` tree.
pub(in crate::pattern_plan) struct InvertTreeFacts {
    /// Per-node summaries indexed by dense preorder `node_id`.
    pub(in crate::pattern_plan) nodes: Vec<InvertNodeFacts>,
    /// Flat array of outgoing edge summaries indexed by `nodes[id].edge_start + edge_idx`.
    pub(in crate::pattern_plan) edges: Vec<InvertEdgeFacts>,
}

/// Seed an initial `InvertNodeFacts` record before kind/test checks refine it.
struct SeededNode(InvertNodeFacts);

impl
    From<(
        &StructuralMatch,
        Count,
        &InvertVocabIndex,
        &SelectiveConditionSlots,
    )> for SeededNode
{
    fn from(
        (shape, edge_start, vocab, selective_slots): (
            &StructuralMatch,
            Count,
            &InvertVocabIndex,
            &SelectiveConditionSlots,
        ),
    ) -> Self {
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
        let cond_narrow = match DirectCaptureSlot::from(shape).0 {
            ControlFlow::Break(slot) if selective_slots.slots.contains(&slot) => {
                InvertPresence::Yes
            }
            ControlFlow::Break(_) | ControlFlow::Continue(()) => InvertPresence::No,
        };
        let initial_depth = match cond_narrow {
            InvertPresence::Yes => NarrowFieldDepth::SelfNode,
            InvertPresence::No => NarrowFieldDepth::None,
        };
        Self(InvertNodeFacts {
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
        })
    }
}

/// Finalize one per-edge summary from its completed child node in O(1).
struct FinalizedEdge(InvertEdgeFacts);

impl
    From<(
        InvertNodeFacts,
        InvertEdgeFacts,
        &StructuralEdge,
        &InvertVocabIndex,
        MultiValuedFields,
    )> for FinalizedEdge
{
    fn from(
        (child, mut ef, edge, vocab, multi_valued_fields): (
            InvertNodeFacts,
            InvertEdgeFacts,
            &StructuralEdge,
            &InvertVocabIndex,
            MultiValuedFields,
        ),
    ) -> Self {
        let direct_multi = match &edge.through {
            EdgePath::Through(wrapper) => {
                multi_valued_fields.multiplicity(wrapper.field) == FieldMultiplicity::Multiple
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
                    if multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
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
                Navigation::Ancestor => match edge.target.kinds.as_slice() {
                    [single]
                        if (vocab.declared_grammar.contains(single)
                            && !vocab.descendant_pairs.contains(&KindReachPair {
                                ancestor: *single,
                                descendant: *single,
                            }))
                            || (!vocab.declared_grammar.contains(single)
                                && vocab.root_kinds.contains(single)) =>
                    {
                        UpwardStepKind::Ancestor
                    }
                    _ => UpwardStepKind::Ineligible,
                },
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
        Self(ef)
    }
}

/// Fold a completed child node and finalized edge into its parent `InvertNodeFacts` in O(1).
struct FoldedParent(InvertNodeFacts);

impl
    From<(
        InvertNodeFacts,
        InvertNodeFacts,
        InvertEdgeFacts,
        &StructuralEdge,
    )> for FoldedParent
{
    fn from(
        (mut dst, child, ef, edge): (
            InvertNodeFacts,
            InvertNodeFacts,
            InvertEdgeFacts,
            &StructuralEdge,
        ),
    ) -> Self {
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
        if edge.navigation == Navigation::Descendant || child.has_descendant == InvertPresence::Yes
        {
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
                    let stepped = SteppedFieldDepth::from(child.narrow_field_depth).0;
                    dst.narrow_field_depth =
                        TighterFieldDepth::from((dst.narrow_field_depth, stepped)).0;
                    if stepped != NarrowFieldDepth::None {
                        dst.narrow_leaf = InvertPresence::Yes;
                    }
                    if ef.multi_fanout == InvertPresence::No {
                        let single_stepped =
                            SteppedFieldDepth::from(child.narrow_single_field_depth).0;
                        dst.narrow_single_field_depth = TighterFieldDepth::from((
                            dst.narrow_single_field_depth,
                            single_stepped,
                        ))
                        .0;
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
        Self(dst)
    }
}

/// Apply one kind check to `InvertNodeFacts` in O(1).
struct CheckedKindFacts(InvertNodeFacts);

impl
    From<(
        InvertNodeFacts,
        MatchElement,
        KindBits,
        Count,
        &InvertVocabIndex,
    )> for CheckedKindFacts
{
    fn from(
        (mut entry, element, kind, node_count, vocab): (
            InvertNodeFacts,
            MatchElement,
            KindBits,
            Count,
            &InvertVocabIndex,
        ),
    ) -> Self {
        if element == MatchElement::Element
            && usize::from(u16::from(kind)) >= usize::from(node_count)
        {
            entry.pure_node = InvertNodeShape::Other;
        }
        if !vocab.root_kinds.contains(&kind) {
            entry.grammar_root = InvertRootStatus::NonRoot;
        }
        Self(entry)
    }
}

/// Apply one local `StructuralTest` to `InvertNodeFacts` in O(1).
struct CheckedTestFacts(InvertNodeFacts);

impl From<(InvertNodeFacts, &StructuralTest)> for CheckedTestFacts {
    fn from((mut entry, test): (InvertNodeFacts, &StructuralTest)) -> Self {
        if matches!(test, StructuralTest::Capture(_)) {
            entry.unbounded = InvertPresence::Yes;
        }
        if SelectiveTestCheck::from(test).0 == InvertPresence::Yes {
            entry.narrow_self = InvertPresence::Yes;
            entry.narrow_field_depth = NarrowFieldDepth::SelfNode;
            entry.narrow_single_field_depth = NarrowFieldDepth::SelfNode;
            entry.narrow_leaf = InvertPresence::Yes;
        }
        Self(entry)
    }
}

/// Initial unpopulated edge facts slot resized into `InvertTreeFacts::edges`.
const BLANK_EDGE_FACTS: InvertEdgeFacts = InvertEdgeFacts {
    target_id: Count(0),
    multi_fanout: InvertPresence::No,
    unbounded_export: InvertPresence::No,
    upward_kind: UpwardStepKind::Ineligible,
};

/// Refine an `InvertEdgeFacts` entry with one `ThroughAny` wrapper branch.
struct CheckedBranchFacts(InvertEdgeFacts);

impl From<(InvertEdgeFacts, &WrapperBranch, MultiValuedFields)> for CheckedBranchFacts {
    fn from(
        (mut ef, branch, multi_valued_fields): (InvertEdgeFacts, &WrapperBranch, MultiValuedFields),
    ) -> Self {
        if matches!(branch.field, WrapperField::Any)
            || matches!(branch.field, WrapperField::Field(field) if multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple)
        {
            ef.multi_fanout = InvertPresence::Yes;
        }
        Self(ef)
    }
}

impl
    From<(
        &StructuralMatch,
        &[MatchCondition],
        Count,
        &InvertVocabIndex,
        MultiValuedFields,
    )> for InvertTreeFacts
{
    fn from(
        (root, conditions, node_count, vocab, multi_valued_fields): (
            &StructuralMatch,
            &[MatchCondition],
            Count,
            &InvertVocabIndex,
            MultiValuedFields,
        ),
    ) -> Self {
        let selective_slots = SelectiveConditionSlots::from(conditions);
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
                    nodes.push(SeededNode::from((shape, edge_start, vocab, &selective_slots)).0);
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
                    stack.extend(shape.edges.iter().enumerate().rev().map(|(idx, edge)| {
                        FactsStep::Enter {
                            shape: &edge.target,
                            parent: ParentLink::Child {
                                parent_id: node_id,
                                edge_slot: Count(edge_start.0 + idx),
                                edge,
                            },
                        }
                    }));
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
                FactsStep::KindCheck {
                    node_id,
                    element,
                    kind,
                } => {
                    if let Some(entry) = nodes.get_mut(node_id.0) {
                        *entry =
                            CheckedKindFacts::from((*entry, element, kind, node_count, vocab)).0;
                    }
                }
                FactsStep::TestCheck { node_id, test } => {
                    if let Some(entry) = nodes.get_mut(node_id.0) {
                        *entry = CheckedTestFacts::from((*entry, test)).0;
                    }
                }
                FactsStep::BranchCheck { edge_slot, branch } => {
                    if let Some(ef) = edges.get_mut(edge_slot.0) {
                        *ef = CheckedBranchFacts::from((*ef, branch, multi_valued_fields)).0;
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
                        let FinalizedEdge(final_ef) =
                            FinalizedEdge::from((child, ef, edge, vocab, multi_valued_fields));
                        if let Some(slot) = edges.get_mut(edge_slot.0) {
                            *slot = final_ef;
                        }
                        if let Some(slot) = nodes.get_mut(parent_id.0) {
                            *slot = FoldedParent::from((dst, child, final_ef, edge)).0;
                        }
                    }
                }
            }
        }
        Self { nodes, edges }
    }
}
