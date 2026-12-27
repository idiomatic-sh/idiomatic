//! Sound `Up-Then-Fan-Out` root inversion for lowered `StructuralMatch` trees.
//!
//! Inverts clauses anchored on a leaf node that immediately step upward via `Parent`
//! (or a self-acyclic `Ancestor`) to an enclosing container or grammar root, while
//! preserving exact capture slot ordinals, binding multiplicities, and scan bounds.

use crate::pattern_plan::concepts::invert_facts::schema::selectivity::NarrowFieldDepth;
use crate::pattern_plan::concepts::invert_facts::schema::{
    DirectCaptureSlot, GrammarRootCheck, InvertNodeShape, InvertPresence, InvertRootStatus,
    InvertTreeFacts, InvertVocabIndex, JoinTestSlot, PureNodeCheck, UpwardStepKind,
};
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchCondition, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_table::table::types::Count;
use std::ops::ControlFlow;

/// Outcome of validating a candidate upward inversion chain.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ChainSafety {
    /// All join dependencies and scan bounds are preserved.
    Safe,
    /// Inverting this chain would reorder a dependency or exceed scan bounds.
    Unsafe,
}

/// Optional excluded edge index on a chain band.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExcludedEdge {
    /// All edges belong to side-subtrees.
    None,
    /// Edge at this index continues the upward chain.
    At(Count),
}

/// Capture slot provenance within a candidate upward inversion chain.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotOrigin {
    /// Bound directly on the `band`-th chain node's own `capture` field.
    Root(Count),
    /// Bound inside a non-chain side-subtree of the `band`-th chain node.
    Side(Count),
}

/// Earliest band ordinal that exports a user-visible capture slot.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EarliestBand {
    /// No band inspected so far exports a capture slot.
    None,
    /// Earliest exporting band index.
    At(Count),
}

/// Contiguous slice range inside flat candidate chain steps.
#[derive(Clone, Copy)]
struct ChainSlice {
    /// Start index into flat step buffer.
    start: Count,
    /// Exclusive end index into flat step buffer.
    end: Count,
}

/// Role of a visited shape within its chain band during provenance auditing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BandNodeRole {
    /// Chain node itself, with its preorder id and excluded continuation edge.
    Root {
        /// Preorder node identifier in `InvertTreeFacts`.
        node_id: Count,
        /// Chain continuation edge excluded from side-subtrees.
        excluded: ExcludedEdge,
    },
    /// Nested node inside a band's non-chain side-subtree.
    Side,
}

/// Whether a side edge is directly attached to a chain band node or nested deeper.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SideEdgeSlot {
    /// Direct non-chain side edge with its flat index into `InvertTreeFacts::edges`.
    Direct(Count),
    /// Deeper nested edge inside a band's side-subtree.
    Nested,
}

/// Worklist item for flat single-pass chain band dependency and export validation.
enum BandWork<'a> {
    /// Inspect a chain root or side-subtree shape.
    Shape {
        /// Owning band ordinal (`0` = original root, `k` = final inverted root).
        band: Count,
        /// Whether this shape is the band root or a nested side shape.
        role: BandNodeRole,
        /// Borrowed shape node.
        shape: &'a StructuralMatch,
    },
    /// Inspect a direct or nested edge inside a band's side-subtree.
    Edge {
        /// Owning band ordinal.
        band: Count,
        /// Whether this edge is directly on the band node (checked for export axes).
        slot: SideEdgeSlot,
        /// Borrowed edge.
        edge: &'a StructuralEdge,
    },
    /// Collect inline `Join` slot references from one test slice.
    Tests {
        /// Owning band ordinal.
        band: Count,
        /// Borrowed slice of local structural tests.
        tests: &'a [StructuralTest],
    },
}

/// Accumulated band provenance and export state produced by one flat validation walk.
struct ChainAudit {
    /// Safety verdict after recording provenance (before final reference checks).
    status: ChainSafety,
    /// Slot provenance table mapping each bound slot to its owning band.
    origins: FxHashMap<Count, SlotOrigin>,
    /// Flat `(band, ref_slot)` list of all inline `Join` and `EdgeKey` references.
    refs: Vec<(Count, Count)>,
    /// Earliest band index exporting a capture slot.
    earliest_export: EarliestBand,
    /// Band indices containing at least one unkeyed unbounded exporting side-edge.
    unbounded_side_bands: Vec<Count>,
}

/// Seeded worklist built from a chain of edge indices starting at `root`.
struct SeededBandWork<'a>(ControlFlow<(), Vec<BandWork<'a>>>);

impl<'a> From<(&'a StructuralMatch, &[Count], &InvertTreeFacts)> for SeededBandWork<'a> {
    fn from((root, steps, facts): (&'a StructuralMatch, &[Count], &InvertTreeFacts)) -> Self {
        let mut work = Vec::with_capacity(steps.len() * 4 + 8);
        let mut cur = root;
        let mut cur_id = Count(0);
        let first_excl = match steps.first() {
            Some(&idx) => ExcludedEdge::At(idx),
            None => ExcludedEdge::None,
        };
        work.push(BandWork::Shape {
            band: Count(0),
            role: BandNodeRole::Root {
                node_id: cur_id,
                excluded: first_excl,
            },
            shape: cur,
        });
        for (hop, &edge_idx) in steps.iter().enumerate() {
            let Some(edge) = cur.edges.get(edge_idx.0) else {
                return Self(ControlFlow::Break(()));
            };
            let Some(parent_facts) = facts.nodes.get(cur_id.0) else {
                return Self(ControlFlow::Break(()));
            };
            let Some(edge_facts) = facts.edges.get(parent_facts.edge_start.0 + edge_idx.0) else {
                return Self(ControlFlow::Break(()));
            };
            cur = &edge.target;
            cur_id = edge_facts.target_id;
            let excluded = match steps.get(hop + 1) {
                Some(&next_idx) => ExcludedEdge::At(next_idx),
                None => ExcludedEdge::None,
            };
            work.push(BandWork::Shape {
                band: Count(hop + 1),
                role: BandNodeRole::Root {
                    node_id: cur_id,
                    excluded,
                },
                shape: cur,
            });
        }
        Self(ControlFlow::Continue(work))
    }
}

/// Return the earlier of two export bands.
struct EarlierBand(EarliestBand);

impl From<(EarliestBand, Count)> for EarlierBand {
    fn from((current, band): (EarliestBand, Count)) -> Self {
        Self(match current {
            EarliestBand::At(prev) if prev.0 <= band.0 => EarliestBand::At(prev),
            EarliestBand::At(_) | EarliestBand::None => EarliestBand::At(band),
        })
    }
}

/// O(1) lookup outcome for one side-edge audit step.
struct DirectEdgeAudit {
    /// Whether the lookup succeeded.
    status: ChainSafety,
    /// Whether this edge is an unkeyed unbounded exporting axis.
    unbounded: InvertPresence,
    /// Whether this edge exports any capture slot.
    exports: InvertPresence,
}

impl From<(SideEdgeSlot, &StructuralEdge, &InvertTreeFacts)> for DirectEdgeAudit {
    fn from((slot, edge, facts): (SideEdgeSlot, &StructuralEdge, &InvertTreeFacts)) -> Self {
        let SideEdgeSlot::Direct(edge_slot) = slot else {
            return Self {
                status: ChainSafety::Safe,
                unbounded: InvertPresence::No,
                exports: InvertPresence::No,
            };
        };
        let Some((ef, cf)) = facts
            .edges
            .get(edge_slot.0)
            .and_then(|ef| Some((ef, facts.nodes.get(ef.target_id.0)?)))
        else {
            return Self {
                status: ChainSafety::Unsafe,
                unbounded: InvertPresence::No,
                exports: InvertPresence::No,
            };
        };
        let exports = if !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
            && cf.exports == InvertPresence::Yes
        {
            InvertPresence::Yes
        } else {
            InvertPresence::No
        };
        Self {
            status: ChainSafety::Safe,
            unbounded: ef.unbounded_export,
            exports,
        }
    }
}

impl From<(Vec<BandWork<'_>>, &InvertTreeFacts)> for ChainAudit {
    fn from((mut work, facts): (Vec<BandWork<'_>>, &InvertTreeFacts)) -> Self {
        let mut origins = FxHashMap::with_hasher(FxBuildHasher);
        let mut refs = Vec::with_capacity(8);
        let mut earliest_export = EarliestBand::None;
        let mut unbounded_side_bands = Vec::with_capacity(8);
        let mut status = ChainSafety::Safe;
        while let Some(item) = work.pop() {
            match item {
                BandWork::Shape { band, role, shape } => {
                    let origin = match role {
                        BandNodeRole::Root { .. } => SlotOrigin::Root(band),
                        BandNodeRole::Side => SlotOrigin::Side(band),
                    };
                    if let ControlFlow::Break(bound_slot) = DirectCaptureSlot::from(shape).0 {
                        if origins.get(&bound_slot).is_some_and(|&prev| prev != origin) {
                            status = ChainSafety::Unsafe;
                            break;
                        }
                        origins.extend([(bound_slot, origin)]);
                    }
                    work.push(BandWork::Tests {
                        band,
                        tests: shape.tests.as_slice(),
                    });
                    match role {
                        BandNodeRole::Root { node_id, excluded } => {
                            if matches!(
                                shape.capture,
                                CaptureMode::Project | CaptureMode::Operand(_)
                            ) {
                                earliest_export = EarlierBand::from((earliest_export, band)).0;
                            }
                            let Some(pf) = facts.nodes.get(node_id.0) else {
                                status = ChainSafety::Unsafe;
                                break;
                            };
                            let start = pf.edge_start.0;
                            work.extend(shape.edges.iter().enumerate().filter_map(|(i, edge)| {
                                (excluded != ExcludedEdge::At(Count(i))).then_some(BandWork::Edge {
                                    band,
                                    slot: SideEdgeSlot::Direct(Count(start + i)),
                                    edge,
                                })
                            }));
                        }
                        BandNodeRole::Side => {
                            work.extend(shape.edges.iter().map(|edge| BandWork::Edge {
                                band,
                                slot: SideEdgeSlot::Nested,
                                edge,
                            }));
                        }
                    }
                }
                BandWork::Edge { band, slot, edge } => {
                    let check = DirectEdgeAudit::from((slot, edge, facts));
                    if check.status == ChainSafety::Unsafe {
                        status = ChainSafety::Unsafe;
                        break;
                    }
                    if check.unbounded == InvertPresence::Yes {
                        unbounded_side_bands.push(band);
                    }
                    if check.exports == InvertPresence::Yes {
                        earliest_export = EarlierBand::from((earliest_export, band)).0;
                    }
                    if let EdgeKey::Equal { owner, .. } = edge.key {
                        refs.push((band, owner));
                    }
                    if let EdgePath::ThroughAny(branches) = &edge.through {
                        work.extend(branches.iter().map(|branch| BandWork::Tests {
                            band,
                            tests: branch.tests.as_slice(),
                        }));
                    }
                    work.push(BandWork::Shape {
                        band,
                        role: BandNodeRole::Side,
                        shape: &edge.target,
                    });
                }
                BandWork::Tests { band, tests } => {
                    refs.extend(tests.iter().filter_map(|test| {
                        JoinTestSlot::from(test)
                            .0
                            .break_value()
                            .map(|slot| (band, slot))
                    }));
                }
            }
        }
        Self {
            status,
            origins,
            refs,
            earliest_export,
            unbounded_side_bands,
        }
    }
}

/// Complete soundness validation of one candidate upward inversion chain.
struct ValidatedChain(ChainSafety);

impl From<(&StructuralMatch, &[Count], &InvertTreeFacts)> for ValidatedChain {
    fn from((root, steps, facts): (&StructuralMatch, &[Count], &InvertTreeFacts)) -> Self {
        let SeededBandWork(ControlFlow::Continue(work)) =
            SeededBandWork::from((root, steps, facts))
        else {
            return Self(ChainSafety::Unsafe);
        };
        let audit = ChainAudit::from((work, facts));
        if audit.status == ChainSafety::Unsafe {
            return Self(ChainSafety::Unsafe);
        }
        for &(band, slot) in &audit.refs {
            match audit.origins.get(&slot) {
                Some(&SlotOrigin::Root(owner_band)) if owner_band.0 >= band.0 => {}
                Some(&SlotOrigin::Side(owner_band)) if owner_band == band => {}
                Some(&SlotOrigin::Root(_) | &SlotOrigin::Side(_)) | None => {
                    return Self(ChainSafety::Unsafe);
                }
            }
        }
        if let EarliestBand::At(first_export) = audit.earliest_export
            && audit
                .unbounded_side_bands
                .iter()
                .any(|&band| band.0 > first_export.0)
        {
            return Self(ChainSafety::Unsafe);
        }
        Self(ChainSafety::Safe)
    }
}

/// Selected root inversion plan to apply in place.
enum InversionPlan {
    /// No sound and profitable inversion applies.
    None,
    /// Rotate a chain of `Parent` edge indices up to a grammar root.
    ParentChain(Vec<Count>),
    /// Rotate one upward edge (`Parent` -> `Child` or `Ancestor` -> `Descendant`).
    SingleStep {
        /// Edge index on the original root.
        edge_idx: Count,
        /// Replacement downward navigation axis.
        axis: Navigation,
    },
}

/// Iterative DFS frame for collecting `Parent` chains reaching a grammar root.
struct ChainSearchFrame<'a> {
    /// Current node along the upward `Parent` chain.
    node: &'a StructuralMatch,
    /// Preorder identifier of `node`.
    node_id: Count,
    /// Next outgoing edge index to inspect on `node`.
    next_edge: Count,
}

/// Flat CSR storage of candidate `Parent` chains reaching a declared grammar root.
struct RootParentCandidates {
    /// Concatenated step indices across all discovered root-reaching chains.
    steps: Vec<Count>,
    /// Per-chain slice bounds into `steps`.
    ranges: Vec<ChainSlice>,
}

impl From<(&StructuralMatch, &InvertTreeFacts, &InvertVocabIndex)> for RootParentCandidates {
    fn from((root, facts, vocab): (&StructuralMatch, &InvertTreeFacts, &InvertVocabIndex)) -> Self {
        let mut steps = Vec::with_capacity(16);
        let mut ranges = Vec::with_capacity(2);
        if vocab.root_kinds.is_empty() {
            return Self { steps, ranges };
        }
        let mut stack = Vec::with_capacity(8);
        stack.push(ChainSearchFrame {
            node: root,
            node_id: Count(0),
            next_edge: Count(0),
        });
        let mut path = Vec::with_capacity(8);
        while let Some(frame) = stack.last_mut() {
            let Some(edge) = frame.node.edges.get(frame.next_edge.0) else {
                stack.truncate(stack.len().saturating_sub(1));
                path.truncate(path.len().saturating_sub(1));
                continue;
            };
            let edge_idx = frame.next_edge;
            frame.next_edge.0 += 1;
            let Some(pf) = facts.nodes.get(frame.node_id.0) else {
                continue;
            };
            let Some(ef) = facts.edges.get(pf.edge_start.0 + edge_idx.0) else {
                continue;
            };
            if ef.upward_kind != UpwardStepKind::Parent {
                continue;
            }
            let Some(tf) = facts.nodes.get(ef.target_id.0) else {
                continue;
            };
            path.push(edge_idx);
            if tf.grammar_root == InvertRootStatus::GrammarRoot {
                let start = Count(steps.len());
                steps.extend_from_slice(path.as_slice());
                ranges.push(ChainSlice {
                    start,
                    end: Count(steps.len()),
                });
                path.truncate(path.len().saturating_sub(1));
                continue;
            }
            stack.push(ChainSearchFrame {
                node: &edge.target,
                node_id: ef.target_id,
                next_edge: Count(0),
            });
        }
        Self { steps, ranges }
    }
}

/// Highest-priority sound and profitable inversion plan selected for `root`.
struct SelectedPlan(InversionPlan);

impl From<(&StructuralMatch, &InvertTreeFacts, &InvertVocabIndex)> for SelectedPlan {
    fn from((root, facts, vocab): (&StructuralMatch, &InvertTreeFacts, &InvertVocabIndex)) -> Self {
        let candidates = RootParentCandidates::from((root, facts, vocab));
        if let Some(slice) = candidates.ranges.iter().copied().find(|range| {
            candidates
                .steps
                .get(range.start.0..range.end.0)
                .is_some_and(|path| {
                    ValidatedChain::from((root, path, facts)).0 == ChainSafety::Safe
                })
        }) && let Some(chosen) = candidates.steps.get(slice.start.0..slice.end.0)
        {
            return Self(InversionPlan::ParentChain(chosen.to_vec()));
        }
        let Some(root_facts) = facts.nodes.first().copied() else {
            return Self(InversionPlan::None);
        };
        let range_sib_count = root
            .edges
            .iter()
            .filter(|edge| matches!(edge.navigation, Navigation::After | Navigation::Before))
            .count();
        if let Some(edge_idx) = root.edges.iter().enumerate().find_map(|(idx, edge)| {
            let ef = facts.edges.get(root_facts.edge_start.0 + idx)?;
            let tf = facts.nodes.get(ef.target_id.0)?;
            if ef.upward_kind != UpwardStepKind::Parent {
                return None;
            }
            let root_narrow = root_facts.narrow_leaf == InvertPresence::Yes;
            let target_direct_narrow = tf.narrow_single_field_depth != NarrowFieldDepth::None;
            let fan_out_ok = tf.has_fan_out == InvertPresence::Yes
                && (!root_narrow
                    || (target_direct_narrow && tf.has_multi_fan_out == InvertPresence::Yes));
            let sib_ok =
                range_sib_count > 0 && !root_narrow && edge.target.kinds.len() <= root.kinds.len();
            if !(fan_out_ok || sib_ok) {
                return None;
            }
            let step = Count(idx);
            (ValidatedChain::from((root, [step].as_slice(), facts)).0 == ChainSafety::Safe)
                .then_some(step)
        }) {
            return Self(InversionPlan::SingleStep {
                edge_idx,
                axis: Navigation::Child,
            });
        }
        let root_desc_count = root
            .edges
            .iter()
            .enumerate()
            .filter(|&(idx, edge)| {
                edge.navigation == Navigation::Descendant
                    || facts
                        .edges
                        .get(root_facts.edge_start.0 + idx)
                        .and_then(|ef| facts.nodes.get(ef.target_id.0))
                        .is_some_and(|cf| cf.has_descendant == InvertPresence::Yes)
            })
            .count();
        if let Some(edge_idx) = root.edges.iter().enumerate().find_map(|(idx, _)| {
            let ef = facts.edges.get(root_facts.edge_start.0 + idx)?;
            let tf = facts.nodes.get(ef.target_id.0)?;
            if ef.upward_kind != UpwardStepKind::Ancestor {
                return None;
            }
            let target_desc = usize::from(tf.has_descendant == InvertPresence::Yes);
            if root_desc_count > target_desc
                || tf.has_descendant == InvertPresence::Yes
                || tf.has_range_sibling == InvertPresence::Yes
                || root_facts.narrow_leaf == InvertPresence::Yes
                || tf.has_fan_out != InvertPresence::Yes
            {
                return None;
            }
            let step = Count(idx);
            (ValidatedChain::from((root, [step].as_slice(), facts)).0 == ChainSafety::Safe)
                .then_some(step)
        }) {
            return Self(InversionPlan::SingleStep {
                edge_idx,
                axis: Navigation::Descendant,
            });
        }
        Self(InversionPlan::None)
    }
}

/// Proof witness that sound `Up-Then-Fan-Out` root inversion has been applied to a root shape.
pub(in crate::pattern_plan) struct InvertedRoot;

impl
    From<(
        &mut StructuralMatch,
        &[MatchCondition],
        &KindVocabulary,
        Count,
        MultiValuedFields,
    )> for InvertedRoot
{
    fn from(
        (root, conditions, vocabulary, node_count, multi_valued_fields): (
            &mut StructuralMatch,
            &[MatchCondition],
            &KindVocabulary,
            Count,
            MultiValuedFields,
        ),
    ) -> Self {
        if !root
            .edges
            .iter()
            .any(|edge| matches!(edge.navigation, Navigation::Parent | Navigation::Ancestor))
        {
            return Self;
        }
        if PureNodeCheck::from((&*root, node_count)).0 != InvertNodeShape::PureNode {
            return Self;
        }
        let vocab = InvertVocabIndex::from(vocabulary);
        if GrammarRootCheck::from((root.kinds.as_slice(), &vocab)).0
            == InvertRootStatus::GrammarRoot
        {
            return Self;
        }
        let facts =
            InvertTreeFacts::from((&*root, conditions, node_count, &vocab, multi_valued_fields));
        match SelectedPlan::from((&*root, &facts, &vocab)).0 {
            InversionPlan::None => {}
            InversionPlan::ParentChain(steps) => {
                for edge_idx in steps {
                    if edge_idx.0 >= root.edges.len() {
                        return Self;
                    }
                    let mut tail = root.edges.split_off(edge_idx.0);
                    let mut iter = tail.drain(..);
                    let Some(removed) = iter.next() else {
                        return Self;
                    };
                    root.edges.extend(iter);
                    let old_root = std::mem::replace(root, removed.target);
                    root.edges.push(StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: old_root,
                    });
                }
            }
            InversionPlan::SingleStep { edge_idx, axis } => {
                if edge_idx.0 >= root.edges.len() {
                    return Self;
                }
                let removed = root.edges.remove(edge_idx.0);
                let old_root = std::mem::replace(root, removed.target);
                root.edges.push(StructuralEdge {
                    navigation: axis,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: old_root,
                });
            }
        }
        Self
    }
}
