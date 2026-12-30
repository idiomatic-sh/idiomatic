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
    FileFlow, FlowBlock, FlowEnd, FlowKind, FlowRegion, FlowSite,
};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_language::{FlowOperator, OptionalFlowOperatorSpelling};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Iterative CFG block reachability collector for one function/program region.
struct RegionCollector<'a> {
    /// Source Oxc control-flow graph.
    cfg: &'a ControlFlowGraph,
    /// Pending blocks to explore.
    work: Vec<BlockNodeId>,
    /// Visited native block indices in deterministic order.
    seen: BTreeSet<BlockIdx>,
}

impl RegionCollector<'_> {
    /// Drain `self.work` into `self.seen` and report whether any `Finalize` edge was traversed.
    fn drain(&mut self) -> Flag {
        let graph = self.cfg.graph();
        let mut has_finalize = Flag::Lowered;
        while let Some(blk) = self.work.pop() {
            if !self.seen.insert(BlockIdx(blk.index())) {
                continue;
            }
            self.work
                .extend(graph.edges(blk).filter_map(|edge| match edge.weight() {
                    EdgeType::Normal
                    | EdgeType::Jump
                    | EdgeType::Backedge
                    | EdgeType::Join
                    | EdgeType::Error(ErrorEdgeKind::Explicit) => Some(edge.target()),
                    EdgeType::Finalize => {
                        has_finalize = Flag::Raised;
                        match flow_cleanup::cleanup_body(self.cfg, blk) {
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
}

/// Project one native CFG block into its initial `FlowBlock` shell.
fn build_flow_block(cfg: &ControlFlowGraph, orig: BlockIdx) -> FlowBlock {
    let block = cfg.basic_block(BlockNodeId::new(orig.0));
    let mut end = FlowEnd::Open;
    let mut instructions = Vec::with_capacity(block.instructions().len());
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

    let mut collector = RegionCollector {
        cfg,
        work: vec![entry],
        seen: BTreeSet::new(),
    };
    let has_finalize = collector.drain();

    let regions = if has_finalize == Flag::Raised {
        let map = flow_cleanup::collect_subtree_cleanup_regions(cfg, nodes, owner_id)?;
        collector.work.extend(
            map.iter()
                .flat_map(|(&body, &after)| (body.index()..=after.index()).map(BlockNodeId::new)),
        );
        collector
            .work
            .extend(collector.seen.iter().copied().flat_map(|blk_idx| {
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
        if collector.drain() == Flag::Raised {
            // Additional cleanup edges discovered while expanding finally subgraphs.
        }
        map
    } else {
        BTreeMap::new()
    };

    let native_blocks: Vec<BlockIdx> = collector.seen.into_iter().collect();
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
    let mut populator = RegionSitePopulator {
        nodes,
        block_map: &block_map,
        output: &mut output,
    };
    populator.populate(owner_id, &origins)?;
    Ok(FlowRegion {
        graph: Rc::new(output),
        entry: local_entry,
    })
}

/// Map a binary or logical expression AST node to its closed `FlowOperator`.
fn flow_operator_of(node_kind: AstKind<'_>) -> Result<FlowOperator, WalkError> {
    if let AstKind::LogicalExpression(expr) = node_kind {
        FlowOperator::try_from(OptionalFlowOperatorSpelling::from(expr.operator.as_str()))
            .or(Err(WalkError::Library))
    } else if let AstKind::BinaryExpression(expr) = node_kind {
        FlowOperator::try_from(OptionalFlowOperatorSpelling::from(expr.operator.as_str()))
            .or(Err(WalkError::Library))
    } else {
        Ok(FlowOperator::Absent)
    }
}

/// Stateful builder populating `FileFlow::sites` and block members for one CFG region.
struct RegionSitePopulator<'a> {
    /// Semantic AST node table.
    nodes: &'a AstNodes<'a>,
    /// Native block index to region-local block index map.
    block_map: &'a FxHashMap<BlockIdx, LocalBlockIdx>,
    /// Projected `FileFlow` being populated.
    output: &'a mut FileFlow,
}

impl RegionSitePopulator<'_> {
    /// Populate `FileFlow::sites` and block member lists strictly over `owner_id`'s preorder subtree.
    fn populate(&mut self, owner_id: NodeId, origins: &[Count]) -> Result<(), WalkError> {
        let native = self
            .output
            .blocks
            .len()
            .checked_sub(origins.len())
            .ok_or(WalkError::Library)?;
        let start_idx = owner_id.index();
        let mut site_remap: Vec<usize> =
            Vec::with_capacity(self.nodes.len().saturating_sub(start_idx).min(256));
        for idx in start_idx..self.nodes.len() {
            let nid = NodeId::from_usize(idx);
            let par_orig = self.nodes.parent_id(nid).index();
            if idx > start_idx && par_orig < start_idx {
                break;
            }
            let orig_blk = BlockIdx(self.nodes.cfg_id(nid).index());
            let Some(&local_blk) = self.block_map.get(&orig_blk) else {
                site_remap.push(usize::MAX);
                continue;
            };
            let site_idx = self.output.sites.len();
            site_remap.push(site_idx);
            let node = self.nodes.get_node(nid);
            let node_kind = node.kind();
            let (kind, span, operator, ordinal) = match schemas::map_node_kind(node_kind) {
                NodeForm::Emit(emitted) => {
                    let block = self
                        .output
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
                let mapped = match site_remap.get(par_orig.saturating_sub(start_idx)) {
                    Some(&slot) => slot,
                    None => usize::MAX,
                };
                Count(if mapped == usize::MAX { 0 } else { mapped })
            };
            self.output.sites.push(FlowSite {
                operator,
                span,
                kind,
                parent: local_parent,
                block: Count(local_blk.0),
                ordinal,
            });
        }
        for block in &mut self.output.blocks {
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
            let (originals, copies) = self.output.blocks.split_at_mut(native);
            for (block, origin) in copies.iter_mut().zip(origins) {
                block
                    .members
                    .clone_from(&originals.get(origin.0).ok_or(WalkError::Library)?.members);
            }
        }
        Ok(())
    }
}
