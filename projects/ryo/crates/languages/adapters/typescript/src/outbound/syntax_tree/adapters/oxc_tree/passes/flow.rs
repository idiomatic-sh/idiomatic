//! Lazy CFG reachability and region-scoped `FlowRegion` projection with sound `try ... finally` cleanup edges.

use super::super::schemas;
use super::super::types::{BlockIdx, CleanupTarget, LocalBlockIdx, NodeForm};
use super::flow_cleanup;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use oxc_ast::AstKind;
use oxc_cfg::graph::visit::EdgeRef as _;
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, InstructionKind, ReturnInstructionKind,
};
use oxc_semantic::{AstNodes, NodeId, Semantic};
use oxc_span::GetSpan as _;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEnd, FlowKind, FlowOperator, FlowRegion, FlowSite,
};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Whether a CFG loop condition block always stays inside the loop (blocking normal exit edges).
#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopExit {
    /// Normal exit edges remain traversable.
    Open,
    /// Loop condition is statically always taken (`for (;;)` / `while (true)`).
    AlwaysTaken,
}

/// Whether a loop header or backedge condition is statically always taken (`for (;;)`, `while (true)`).
fn is_always_taken_condition(
    cfg: &ControlFlowGraph,
    nodes: &AstNodes<'_>,
    header: BlockNodeId,
    cond: BlockNodeId,
) -> Flag {
    let instrs = cfg.basic_block(cond).instructions();
    let unconditional = cond == header
        && instrs.is_empty()
        && cfg
            .graph()
            .edges(header)
            .any(|outgoing| matches!(outgoing.weight(), EdgeType::Jump));
    let literal_true = instrs.iter().any(|inst| {
        matches!(inst.kind, InstructionKind::Condition)
            && inst.node_id.is_some_and(|id| {
                matches!(nodes.kind(id), AstKind::BooleanLiteral(lit) if lit.value)
                    && matches!(
                        nodes.parent_kind(id),
                        AstKind::DoWhileStatement(_)
                            | AstKind::WhileStatement(_)
                            | AstKind::ForStatement(_)
                    )
            })
    });
    if unconditional || literal_true {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Mark `cond` as always-taken when it is an unconditional loop header or literal `true` test.
fn mark_always_taken(
    cfg: &ControlFlowGraph,
    nodes: &AstNodes<'_>,
    header: BlockNodeId,
    cond: BlockNodeId,
    loop_exits: &mut [LoopExit],
) {
    if is_always_taken_condition(cfg, nodes, header, cond) == Flag::Raised
        && let Some(slot) = loop_exits.get_mut(cond.index())
    {
        *slot = LoopExit::AlwaysTaken;
    }
}

/// Trace executable CFG blocks, respecting infinite loops without breaks.
pub(in super::super) fn reachable_blocks(semantic: &Semantic<'_>) -> Result<Vec<Flag>, WalkError> {
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    let nodes = semantic.nodes();
    let mut pending = Vec::with_capacity(32);
    pending.push(nodes.cfg_id(nodes.program().node_id.get()));
    let mut reached = vec![Flag::Lowered; graph.node_count()];
    let mut loop_exits = vec![LoopExit::Open; graph.node_count()];
    for edge in graph.edge_references() {
        match edge.weight() {
            EdgeType::NewFunction => pending.push(edge.target()),
            EdgeType::Backedge => {
                let header = edge.target();
                let source = edge.source();
                mark_always_taken(cfg, nodes, header, header, &mut loop_exits);
                if source != header {
                    mark_always_taken(cfg, nodes, header, source, &mut loop_exits);
                }
            }
            EdgeType::Normal
            | EdgeType::Jump
            | EdgeType::Join
            | EdgeType::Finalize
            | EdgeType::Unreachable
            | EdgeType::Error(_) => {}
        }
    }
    while let Some(block) = pending.pop() {
        let flag = reached.get_mut(block.index()).ok_or(WalkError::Library)?;
        if *flag == Flag::Raised || cfg.basic_block(block).is_unreachable() {
            continue;
        }
        *flag = Flag::Raised;
        let skip_normal = loop_exits
            .get(block.index())
            .copied()
            .unwrap_or(LoopExit::Open)
            == LoopExit::AlwaysTaken;
        pending.extend(graph.edges(block).filter_map(|edge| {
            if matches!(edge.weight(), EdgeType::Unreachable)
                || (matches!(edge.weight(), EdgeType::Normal) && skip_normal)
            {
                None
            } else {
                Some(edge.target())
            }
        }));
    }
    Ok(reached)
}

/// Drain a CFG worklist into `seen` and report whether any `Finalize` edge was traversed.
fn drain_region_worklist(
    cfg: &ControlFlowGraph,
    work: &mut Vec<BlockNodeId>,
    seen: &mut BTreeSet<BlockIdx>,
) -> Flag {
    let graph = cfg.graph();
    let mut has_finalize = Flag::Lowered;
    while let Some(blk) = work.pop() {
        if !seen.insert(BlockIdx(blk.index())) {
            continue;
        }
        work.extend(graph.edges(blk).filter_map(|edge| match edge.weight() {
            EdgeType::Normal
            | EdgeType::Jump
            | EdgeType::Backedge
            | EdgeType::Join
            | EdgeType::Error(ErrorEdgeKind::Explicit) => Some(edge.target()),
            EdgeType::Finalize => {
                has_finalize = Flag::Raised;
                match flow_cleanup::cleanup_body(cfg, blk) {
                    CleanupTarget::Present(body) => Some(body),
                    CleanupTarget::Absent => None,
                }
            }
            EdgeType::Unreachable
            | EdgeType::NewFunction
            | EdgeType::Error(ErrorEdgeKind::Implicit) => None,
        }));
    }
    has_finalize
}

/// Project one native CFG block into its initial `FlowBlock` shell.
fn build_flow_block(cfg: &ControlFlowGraph, orig: BlockIdx) -> FlowBlock {
    let block = cfg.basic_block(BlockNodeId::new(orig.0));
    let mut end = FlowEnd::Open;
    let mut instructions = Vec::new();
    for inst in block.instructions() {
        match inst.kind {
            InstructionKind::ImplicitReturn => end = FlowEnd::Implicit,
            InstructionKind::Return(ReturnInstructionKind::ImplicitUndefined) => {
                end = FlowEnd::Empty;
            }
            InstructionKind::Return(ReturnInstructionKind::NotImplicitUndefined) => {
                end = FlowEnd::Value;
            }
            InstructionKind::Throw => end = FlowEnd::Throw,
            InstructionKind::Condition
            | InstructionKind::Iteration(_)
            | InstructionKind::Statement
            | InstructionKind::Break(_)
            | InstructionKind::Continue(_)
            | InstructionKind::Unreachable => {
                if end == FlowEnd::Open
                    && let Some(id) = inst.node_id
                {
                    instructions.push(id.index().into());
                }
            }
        }
    }
    FlowBlock {
        reachable: if block.is_unreachable() {
            Flag::Lowered
        } else {
            Flag::Raised
        },
        edges: Vec::new(),
        instructions,
        end,
        members: Vec::new(),
    }
}

/// Project only the CFG region reachable from `(owner_id, entry)` into a compact `FlowRegion`.
pub(in super::super) fn build_flow_region(
    semantic: &Semantic<'_>,
    owner_id: NodeId,
    entry: BlockNodeId,
) -> Result<FlowRegion, WalkError> {
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    let nodes = semantic.nodes();

    let mut seen: BTreeSet<BlockIdx> = BTreeSet::new();
    let mut work: Vec<BlockNodeId> = vec![entry];
    let has_finalize = drain_region_worklist(cfg, &mut work, &mut seen);

    let regions = if has_finalize == Flag::Raised {
        let map = flow_cleanup::collect_subtree_cleanup_regions(cfg, nodes, owner_id)?;
        work.extend(
            map.iter()
                .flat_map(|(&body, &after)| (body.index()..=after.index()).map(BlockNodeId::new)),
        );
        work.extend(seen.iter().copied().flat_map(|blk_idx| {
            let blk = BlockNodeId::new(blk_idx.0);
            let has_cleanup = matches!(
                flow_cleanup::cleanup_body(cfg, blk),
                CleanupTarget::Present(_)
            );
            graph.edges(blk).filter_map(move |edge| {
                (has_cleanup && matches!(edge.weight(), EdgeType::Unreachable))
                    .then_some(edge.target())
            })
        }));
        if drain_region_worklist(cfg, &mut work, &mut seen) == Flag::Raised {
            // Additional cleanup edges discovered while expanding finally subgraphs.
        }
        map
    } else {
        BTreeMap::new()
    };

    let native_blocks: Vec<BlockIdx> = seen.into_iter().collect();
    let block_map: FxHashMap<BlockIdx, LocalBlockIdx> = native_blocks
        .iter()
        .enumerate()
        .map(|(local, &orig)| (orig, LocalBlockIdx(local)))
        .collect();
    let mut explicit_catch: FxHashMap<BlockIdx, BlockNodeId> =
        FxHashMap::with_hasher(FxBuildHasher);
    for (orig, edge) in native_blocks.iter().copied().flat_map(|orig| {
        graph
            .edges(BlockNodeId::new(orig.0))
            .map(move |edge| (orig, edge))
    }) {
        if matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit))
            && !explicit_catch.contains_key(&orig)
        {
            explicit_catch.extend([(orig, edge.target())]);
        }
    }
    let local_entry = Count(
        block_map
            .get(&BlockIdx(entry.index()))
            .ok_or(WalkError::Library)?
            .0,
    );

    let mut output = FileFlow {
        blocks: native_blocks
            .iter()
            .map(|&orig| build_flow_block(cfg, orig))
            .collect(),
        sites: Vec::new(),
    };

    let copies = flow_cleanup::wire_region_edges(
        cfg,
        &native_blocks,
        &block_map,
        &explicit_catch,
        &regions,
        &mut output,
    )?;
    let origins = if copies.is_empty() {
        Vec::new()
    } else {
        flow_cleanup::link_region_copies(
            &native_blocks,
            &block_map,
            &explicit_catch,
            &regions,
            copies,
            &mut output,
        )?
    };
    populate_region_sites(nodes, owner_id, &block_map, &mut output, &origins)?;
    Ok(FlowRegion {
        graph: Rc::new(output),
        entry: local_entry,
    })
}

/// Map a binary or logical expression AST node to its closed `FlowOperator`.
fn flow_operator_of(node_kind: AstKind<'_>) -> Result<FlowOperator, WalkError> {
    if let AstKind::LogicalExpression(expr) = node_kind {
        FlowOperator::from_spelling(expr.operator.as_str()).or(Err(WalkError::Library))
    } else if let AstKind::BinaryExpression(expr) = node_kind {
        FlowOperator::from_spelling(expr.operator.as_str()).or(Err(WalkError::Library))
    } else {
        Ok(FlowOperator::Absent)
    }
}

/// Populate `FileFlow::sites` and block member lists strictly over `owner_id`'s preorder subtree.
fn populate_region_sites(
    nodes: &AstNodes<'_>,
    owner_id: NodeId,
    block_map: &FxHashMap<BlockIdx, LocalBlockIdx>,
    output: &mut FileFlow,
    origins: &[Count],
) -> Result<(), WalkError> {
    let native = output
        .blocks
        .len()
        .checked_sub(origins.len())
        .ok_or(WalkError::Library)?;
    let start_idx = owner_id.index();
    let mut site_remap: Vec<usize> = Vec::new();
    for idx in start_idx..nodes.len() {
        let nid = NodeId::from_usize(idx);
        let par_orig = nodes.parent_id(nid).index();
        if idx > start_idx && par_orig < start_idx {
            break;
        }
        let orig_blk = BlockIdx(nodes.cfg_id(nid).index());
        let Some(&local_blk) = block_map.get(&orig_blk) else {
            site_remap.push(usize::MAX);
            continue;
        };
        let site_idx = output.sites.len();
        site_remap.push(site_idx);
        let node = nodes.get_node(nid);
        let node_kind = node.kind();
        let (kind, span, operator, ordinal) = match schemas::map_node_kind(node_kind) {
            NodeForm::Emit(emitted) => {
                let block = output
                    .blocks
                    .get_mut(local_blk.0)
                    .ok_or(WalkError::Library)?;
                let ord = if block.reachable == Flag::Raised {
                    let next = Count(block.members.len());
                    block.members.push(Count(site_idx));
                    next
                } else {
                    Count(0)
                };
                let op = flow_operator_of(node_kind)?;
                (
                    FlowKind::Kind(syntax_types::kind_bits(Kind::Node(emitted))),
                    schemas::byte_span(node.span()),
                    op,
                    ord,
                )
            }
            NodeForm::Transparent => (
                FlowKind::Transparent,
                ByteSpan {
                    start: Offset(0),
                    end: Offset(0),
                },
                FlowOperator::Absent,
                Count(0),
            ),
        };
        let local_parent = if idx == start_idx {
            Count(0)
        } else {
            let mapped = site_remap
                .get(par_orig.saturating_sub(start_idx))
                .copied()
                .unwrap_or(usize::MAX);
            Count(if mapped == usize::MAX { 0 } else { mapped })
        };
        output.sites.push(FlowSite {
            operator,
            span,
            kind,
            parent: local_parent,
            block: Count(local_blk.0),
            ordinal,
        });
    }
    for block in &mut output.blocks {
        block.instructions.retain_mut(|inst| {
            let Some(off) = inst.0.checked_sub(start_idx) else {
                return false;
            };
            let Some(&mapped) = site_remap.get(off) else {
                return false;
            };
            if mapped == usize::MAX {
                return false;
            }
            *inst = Count(mapped);
            true
        });
    }
    if !origins.is_empty() {
        let (originals, copies) = output.blocks.split_at_mut(native);
        for (block, origin) in copies.iter_mut().zip(origins) {
            block
                .members
                .clone_from(&originals.get(origin.0).ok_or(WalkError::Library)?.members);
        }
    }
    Ok(())
}
