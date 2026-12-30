//! Chain provenance auditing and grammar-root candidate collection for root inversion.

use super::invert_selectivity;
use crate::pattern_plan::concepts::lowerer_invert::types::{
    BandNodeRole, BandSlotRef, BandWork, ChainAudit, ChainSafety, ChainSearchFrame, ChainSlice,
    DirectEdgeAudit, EarliestBand, ExcludedEdge, InvertPresence, InvertRootStatus, InvertTreeFacts,
    InvertVocabIndex, RootParentCandidates, SideEdgeSlot, SlotOrigin, UpwardStepKind,
};
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, Seal, StructuralEdge, StructuralMatch,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::table::types::Count;
use std::ops::ControlFlow;

/// Seed the chain-audit worklist from a chain of edge indices starting at `root`.
fn seed_band_work<'a>(
    root: &'a StructuralMatch,
    steps: &[Count],
    facts: &InvertTreeFacts,
) -> ControlFlow<(), Vec<BandWork<'a>>> {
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
            return ControlFlow::Break(());
        };
        let Some(parent_facts) = facts.nodes.get(cur_id.0) else {
            return ControlFlow::Break(());
        };
        let Some(edge_facts) = facts.edges.get(parent_facts.edge_start.0 + edge_idx.0) else {
            return ControlFlow::Break(());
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
    ControlFlow::Continue(work)
}

/// Return the earlier of two export bands.
fn earlier_band(current: EarliestBand, band: Count) -> EarliestBand {
    match current {
        EarliestBand::At(prev) if prev.0 <= band.0 => EarliestBand::At(prev),
        EarliestBand::At(_) | EarliestBand::None => EarliestBand::At(band),
    }
}

/// Perform an O(1) audit lookup for one side-edge step.
fn audit_direct_edge(
    slot: SideEdgeSlot,
    edge: &StructuralEdge,
    facts: &InvertTreeFacts,
) -> DirectEdgeAudit {
    let SideEdgeSlot::Direct(edge_slot) = slot else {
        return DirectEdgeAudit {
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
        return DirectEdgeAudit {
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
    DirectEdgeAudit {
        status: ChainSafety::Safe,
        unbounded: ef.unbounded_export,
        exports,
    }
}

/// Schedule outgoing edges of a band shape onto `work`.
pub(super) fn push_band_shape_edges<'a>(
    work: &mut Vec<BandWork<'a>>,
    band: Count,
    role: BandNodeRole,
    shape: &'a StructuralMatch,
    facts: &InvertTreeFacts,
) -> ChainSafety {
    match role {
        BandNodeRole::Root { node_id, excluded } => {
            let Some(pf) = facts.nodes.get(node_id.0) else {
                return ChainSafety::Unsafe;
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
    ChainSafety::Safe
}

/// Accumulate band provenance and export state in one flat worklist walk.
pub(super) fn audit_chain(mut work: Vec<BandWork<'_>>, facts: &InvertTreeFacts) -> ChainAudit {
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
                if let ControlFlow::Break(bound_slot) =
                    invert_selectivity::direct_capture_slot(shape)
                {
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
                if matches!(role, BandNodeRole::Root { .. })
                    && matches!(
                        shape.capture,
                        CaptureMode::Project | CaptureMode::Operand(_)
                    )
                {
                    earliest_export = earlier_band(earliest_export, band);
                }
                if push_band_shape_edges(&mut work, band, role, shape, facts) == ChainSafety::Unsafe
                {
                    status = ChainSafety::Unsafe;
                    break;
                }
            }
            BandWork::Edge { band, slot, edge } => {
                let check = audit_direct_edge(slot, edge, facts);
                if check.status == ChainSafety::Unsafe {
                    status = ChainSafety::Unsafe;
                    break;
                }
                if check.unbounded == InvertPresence::Yes {
                    unbounded_side_bands.push(band);
                }
                if check.exports == InvertPresence::Yes {
                    earliest_export = earlier_band(earliest_export, band);
                }
                if let EdgeKey::Equal { owner, .. } = edge.key {
                    refs.push(BandSlotRef { band, slot: owner });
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
                    invert_selectivity::join_test_slot(test)
                        .break_value()
                        .map(|slot| BandSlotRef { band, slot })
                }));
            }
        }
    }
    ChainAudit {
        status,
        origins,
        refs,
        earliest_export,
        unbounded_side_bands,
    }
}

/// Validate complete soundness of one candidate upward inversion chain.
pub(super) fn validate_chain(
    root: &StructuralMatch,
    steps: &[Count],
    facts: &InvertTreeFacts,
) -> ChainSafety {
    let ControlFlow::Continue(work) = seed_band_work(root, steps, facts) else {
        return ChainSafety::Unsafe;
    };
    let audit = audit_chain(work, facts);
    if audit.status == ChainSafety::Unsafe {
        return ChainSafety::Unsafe;
    }
    for entry in &audit.refs {
        match audit.origins.get(&entry.slot) {
            Some(&SlotOrigin::Root(owner_band)) if owner_band.0 >= entry.band.0 => {}
            Some(&SlotOrigin::Side(owner_band)) if owner_band == entry.band => {}
            Some(&SlotOrigin::Root(_) | &SlotOrigin::Side(_)) | None => {
                return ChainSafety::Unsafe;
            }
        }
    }
    if let EarliestBand::At(first_export) = audit.earliest_export
        && audit
            .unbounded_side_bands
            .iter()
            .any(|&band| band.0 > first_export.0)
    {
        return ChainSafety::Unsafe;
    }
    ChainSafety::Safe
}

/// Collect candidate `Parent` chains reaching a declared grammar root into flat CSR storage.
pub(super) fn collect_root_parent_candidates(
    root: &StructuralMatch,
    facts: &InvertTreeFacts,
    vocab: &InvertVocabIndex,
) -> RootParentCandidates {
    let mut steps = Vec::with_capacity(16);
    let mut ranges = Vec::with_capacity(2);
    if vocab.root_kinds.is_empty() {
        return RootParentCandidates { steps, ranges };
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
    RootParentCandidates { steps, ranges }
}
