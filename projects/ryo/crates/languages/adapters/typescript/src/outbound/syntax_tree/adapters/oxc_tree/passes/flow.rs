//! Lazy CFG reachability and `FileFlow` projection with sound `try ... finally` cleanup edges.

use super::super::schemas::{self, NodeFormSchema};
use super::super::types::{CopyKey, CopyMode};
use crate::domain::packages::constants::EMPTY;
use oxc_ast::AstKind;
use oxc_cfg::graph::visit::EdgeRef as _;
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, InstructionKind, ReturnInstructionKind,
};
use oxc_semantic::{AstNodes, Semantic};
use oxc_span::GetSpan as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEdge, FlowEnd, FlowSite,
};
use ryo_language::{Count, Flag};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Trace executable CFG blocks, respecting infinite loops without breaks.
pub(in super::super) fn reachable_blocks(semantic: &Semantic<'_>) -> Result<Vec<Flag>, WalkError> {
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    let nodes = semantic.nodes();
    let mut pending = Vec::with_capacity(32);
    pending.push(nodes.cfg_id(nodes.program().node_id.get()));
    let mut reached = vec![Flag::Lowered; graph.node_count()];
    let mut always_taken = vec![false; graph.node_count()];
    for block in graph.node_indices() {
        for edge in graph.edges(block) {
            match edge.weight() {
                EdgeType::NewFunction => pending.push(edge.target()),
                EdgeType::Backedge => {
                    let header = edge.target();
                    for cond in [header, block] {
                        let instrs = cfg.basic_block(cond).instructions();
                        let unconditional = cond == header
                            && instrs.is_empty()
                            && graph
                                .edges(header)
                                .any(|outgoing| matches!(outgoing.weight(), EdgeType::Jump));
                        if unconditional
                            || instrs.iter().any(|inst| {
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
                            })
                        {
                            if let Some(slot) = always_taken.get_mut(cond.index()) {
                                *slot = true;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    while let Some(block) = pending.pop() {
        let flag = reached.get_mut(block.index()).ok_or(WalkError::Library)?;
        if *flag == Flag::Raised || cfg.basic_block(block).is_unreachable() {
            continue;
        }
        *flag = Flag::Raised;
        let skip_normal = always_taken.get(block.index()).copied().unwrap_or(false);
        for edge in graph.edges(block) {
            if matches!(edge.weight(), EdgeType::Unreachable)
                || (matches!(edge.weight(), EdgeType::Normal) && skip_normal)
            {
                continue;
            }
            pending.push(edge.target());
        }
    }
    Ok(reached)
}

/// Project Oxc's control-flow graph lazily into `FileFlow`.
pub(in super::super) fn build_file_flow(semantic: &Semantic<'_>) -> Result<FileFlow, WalkError> {
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    let nodes = semantic.nodes();
    let mut output = FileFlow {
        blocks: Vec::with_capacity(graph.node_count()),
        sites: Vec::new(),
    };
    for index in graph.node_indices() {
        let block = cfg.basic_block(index);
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
        output.blocks.push(FlowBlock {
            reachable: if block.is_unreachable() {
                Flag::Lowered
            } else {
                Flag::Raised
            },
            edges: Vec::new(),
            instructions,
            end,
            members: Vec::new(),
        });
    }
    let regions = collect_cleanup_regions(cfg, nodes)?;
    let copies = wire_cfg_edges(cfg, &regions, &mut output)?;
    let origins = link_cleanup_copies(cfg, &regions, copies, &mut output)?;
    populate_flow_sites(nodes, &mut output, &origins)?;
    Ok(output)
}

/// Pair each `try ... finally` body with its continuation block in CFG order.
fn collect_cleanup_regions(
    cfg: &ControlFlowGraph,
    nodes: &AstNodes<'_>,
) -> Result<BTreeMap<BlockNodeId, BlockNodeId>, WalkError> {
    let mut bodies = BTreeMap::new();
    for node in nodes.iter() {
        if let AstKind::TryStatement(stmt) = node.kind()
            && let Some(fin) = &stmt.finalizer
        {
            let _prev = bodies.insert(
                nodes.cfg_id(stmt.block.node_id.get()),
                nodes.cfg_id(fin.node_id.get()),
            );
        }
    }
    if bodies.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut regions = BTreeMap::new();
    let mut transfers = cfg.graph().edge_references().filter(|edge| {
        matches!(
            edge.weight(),
            EdgeType::Normal | EdgeType::Join | EdgeType::Unreachable
        )
    });
    while let Some(edge) = transfers.next() {
        if let Some(body) = bodies.remove(&edge.target()) {
            let exit = transfers.next().ok_or(WalkError::Library)?;
            let _prev = regions.insert(body, exit.target());
        }
    }
    Ok(regions)
}

/// Determine whether a block's cleanup continuation ends in an empty implicit return.
fn interrupted_mode(
    output: &FileFlow,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    body: BlockNodeId,
) -> Result<CopyMode, WalkError> {
    let after = regions.get(&body).ok_or(WalkError::Library)?;
    let next = output.blocks.get(after.index()).ok_or(WalkError::Library)?;
    Ok(
        if next.end == FlowEnd::Implicit && next.instructions.is_empty() {
            CopyMode::Interrupted
        } else {
            CopyMode::UncaughtThrow
        },
    )
}

/// Route a protected block's control transfers through its enclosing `finally` cleanup body.
fn route_protected_edges(
    cfg: &ControlFlowGraph,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    output: &mut FileFlow,
    copies: &mut BTreeMap<CopyKey, Count>,
    idx: BlockNodeId,
    body: BlockNodeId,
    edges: &mut Vec<(FlowEdge, Count)>,
) -> Result<(), WalkError> {
    let end = output
        .blocks
        .get(idx.index())
        .ok_or(WalkError::Library)?
        .end;
    let has_break_or_continue = cfg.basic_block(idx).instructions().iter().any(|inst| {
        matches!(
            inst.kind,
            InstructionKind::Break(_) | InstructionKind::Continue(_)
        )
    });
    if has_break_or_continue {
        let current = std::mem::take(edges);
        for (edge_kind, target) in current {
            if cleanup_body(cfg, BlockNodeId::new(target.0)) == Some(body) {
                edges.push((edge_kind, target));
            } else {
                let via = clone_region(
                    output,
                    regions,
                    copies,
                    CopyKey {
                        mode: CopyMode::Jump(target),
                        body,
                    },
                )?;
                edges.push((edge_kind, via));
            }
        }
    }
    if !edges.is_empty() || end == FlowEnd::Throw {
        return Ok(());
    }
    let has_unreachable = cfg
        .graph()
        .edges(idx)
        .any(|edge| matches!(edge.weight(), EdgeType::Unreachable));
    if end == FlowEnd::Open && !has_unreachable {
        edges.push((FlowEdge::Control, Count(body.index())));
    } else if end == FlowEnd::Empty {
        let to = clone_region(
            output,
            regions,
            copies,
            CopyKey {
                mode: CopyMode::ReturnEmpty,
                body,
            },
        )?;
        edges.push((FlowEdge::Control, to));
    } else if end == FlowEnd::Value {
        let to = clone_region(
            output,
            regions,
            copies,
            CopyKey {
                mode: CopyMode::ReturnValue,
                body,
            },
        )?;
        edges.push((FlowEdge::Control, to));
    } else if has_break_or_continue {
        for edge in cfg.graph().edges(idx) {
            if matches!(edge.weight(), EdgeType::Unreachable)
                && cleanup_body(cfg, edge.target()) != Some(body)
            {
                let to = clone_region(
                    output,
                    regions,
                    copies,
                    CopyKey {
                        mode: CopyMode::Jump(Count(edge.target().index())),
                        body,
                    },
                )?;
                edges.push((FlowEdge::Control, to));
            }
        }
    } else {
        let to = clone_region(
            output,
            regions,
            copies,
            CopyKey {
                mode: CopyMode::ReturnValue,
                body,
            },
        )?;
        edges.push((FlowEdge::Control, to));
    }
    Ok(())
}

/// Wire CFG normal and exception edges across native blocks and allocate cleanup copies.
fn wire_cfg_edges(
    cfg: &ControlFlowGraph,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    output: &mut FileFlow,
) -> Result<BTreeMap<CopyKey, Count>, WalkError> {
    let mut copies: BTreeMap<CopyKey, Count> = BTreeMap::new();
    for idx in cfg.graph().node_indices() {
        let mut edges: Vec<(FlowEdge, Count)> = Vec::new();
        let end = output
            .blocks
            .get(idx.index())
            .ok_or(WalkError::Library)?
            .end;
        if end == FlowEnd::Open {
            for edge in cfg.graph().edges(idx) {
                if matches!(
                    edge.weight(),
                    EdgeType::Normal | EdgeType::Jump | EdgeType::Backedge | EdgeType::Join
                ) {
                    edges.push((FlowEdge::Control, edge.target().index().into()));
                }
            }
        }
        let catch = cfg
            .graph()
            .edges(idx)
            .find(|edge| matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit)))
            .map(|edge| edge.target());
        let mut exc = catch.map(|target| Count(target.index()));
        if !regions.is_empty()
            && let Some(body) = cleanup_body(cfg, idx)
        {
            let had_edges = !edges.is_empty();
            route_protected_edges(cfg, regions, output, &mut copies, idx, body, &mut edges)?;
            let body_catch = cfg
                .graph()
                .edges(body)
                .find(|edge| matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit)))
                .map(|edge| edge.target());
            if catch == body_catch {
                let mode = if catch.is_some() || end == FlowEnd::Throw {
                    CopyMode::CaughtThrow
                } else if had_edges {
                    interrupted_mode(output, regions, body)?
                } else {
                    CopyMode::UncaughtThrow
                };
                exc = Some(clone_region(
                    output,
                    regions,
                    &mut copies,
                    CopyKey { mode, body },
                )?);
            }
        }
        if let Some(target) = exc {
            edges.push((FlowEdge::Exception, target));
        }
        output
            .blocks
            .get_mut(idx.index())
            .ok_or(WalkError::Library)?
            .edges = edges;
    }
    Ok(copies)
}

/// Retarget edges inside cloned `finally` cleanup blocks and record each copy's origin block.
fn link_cleanup_copies(
    cfg: &ControlFlowGraph,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    copies: BTreeMap<CopyKey, Count>,
    output: &mut FileFlow,
) -> Result<Vec<Count>, WalkError> {
    let native = cfg.graph().node_count();
    let mut origins = vec![Count(0); output.blocks.len() - native];
    for (CopyKey { mode, body }, entry) in copies {
        let after = regions.get(&body).ok_or(WalkError::Library)?.index();
        let body_catch = cfg
            .graph()
            .edges(body)
            .find(|edge| matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit)))
            .map(|edge| edge.target());
        for src in body.index()..after {
            let mut edges = output
                .blocks
                .get(src)
                .ok_or(WalkError::Library)?
                .edges
                .clone();
            edges.retain_mut(|(_, target)| {
                if (body.index()..after).contains(&target.0) {
                    *target = Count(entry.0 + target.0 - body.index());
                    return true;
                }
                if target.0 == after {
                    if let CopyMode::Jump(dest) = mode {
                        *target = dest;
                        return true;
                    }
                    if mode == CopyMode::CaughtThrow
                        && let Some(catch_block) = body_catch
                    {
                        *target = Count(catch_block.index());
                    } else {
                        return false;
                    }
                }
                true
            });
            let dst = entry.0 + src - body.index();
            *origins.get_mut(dst - native).ok_or(WalkError::Library)? = Count(src);
            let blk = output.blocks.get_mut(dst).ok_or(WalkError::Library)?;
            if !edges.iter().any(|(edge, _)| *edge == FlowEdge::Control) {
                blk.end = match mode {
                    CopyMode::UncaughtThrow => FlowEnd::Throw,
                    CopyMode::CaughtThrow if blk.end == FlowEnd::Open => FlowEnd::Throw,
                    CopyMode::ReturnEmpty if blk.end == FlowEnd::Open => FlowEnd::Empty,
                    CopyMode::ReturnValue if blk.end == FlowEnd::Open => FlowEnd::Value,
                    CopyMode::ReturnEmpty
                    | CopyMode::ReturnValue
                    | CopyMode::Jump(_)
                    | CopyMode::CaughtThrow
                    | CopyMode::Interrupted => blk.end,
                };
            }
            blk.edges = edges;
        }
    }
    Ok(origins)
}

/// Locate the first executable block of a `finally` cleanup attached to `block`.
fn cleanup_body(cfg: &ControlFlowGraph, block: BlockNodeId) -> Option<BlockNodeId> {
    let harness = cfg
        .graph()
        .edges(block)
        .find(|edge| matches!(edge.weight(), EdgeType::Finalize))?;
    cfg.graph()
        .edges(harness.target())
        .find(|edge| matches!(edge.weight(), EdgeType::Normal))
        .map(|edge| edge.target())
}

/// Clone a `finally` region once per transfer mode.
fn clone_region(
    output: &mut FileFlow,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    copies: &mut BTreeMap<CopyKey, Count>,
    key: CopyKey,
) -> Result<Count, WalkError> {
    match copies.entry(key) {
        Entry::Occupied(slot) => Ok(*slot.get()),
        Entry::Vacant(slot) => {
            let after = regions.get(&key.body).ok_or(WalkError::Library)?;
            let idx = Count(output.blocks.len());
            output
                .blocks
                .extend_from_within(key.body.index()..after.index());
            Ok(*slot.insert(idx))
        }
    }
}

/// Populate `FileFlow::sites` and block member lists directly from Oxc's preorder `AstNodes`.
fn populate_flow_sites(
    nodes: &AstNodes<'_>,
    output: &mut FileFlow,
    origins: &[Count],
) -> Result<(), WalkError> {
    let native = output
        .blocks
        .len()
        .checked_sub(origins.len())
        .ok_or(WalkError::Library)?;
    output.sites.reserve_exact(nodes.len());
    for node in nodes.iter() {
        let blk = nodes.cfg_id(node.id()).index();
        let kind = match schemas::map_node_kind(node.kind()) {
            NodeFormSchema::Emit(emitted) => emitted.into(),
            NodeFormSchema::Transparent => EMPTY,
        };
        let block = output.blocks.get_mut(blk).ok_or(WalkError::Library)?;
        let ordinal = if !kind.is_empty() && block.reachable == Flag::Raised {
            let ord = Count(block.members.len());
            block.members.push(Count(output.sites.len()));
            ord
        } else {
            Count(0)
        };
        let operator = if let AstKind::LogicalExpression(expr) = node.kind() {
            expr.operator.as_str()
        } else if let AstKind::BinaryExpression(expr) = node.kind() {
            expr.operator.as_str()
        } else {
            EMPTY
        };
        output.sites.push(FlowSite {
            operator,
            span: schemas::byte_span(node.span()),
            kind,
            parent: Count(nodes.parent_id(node.id()).index()),
            block: Count(blk),
            ordinal,
        });
    }
    let (originals, copies) = output.blocks.split_at_mut(native);
    for (block, origin) in copies.iter_mut().zip(origins) {
        block
            .members
            .clone_from(&originals.get(origin.0).ok_or(WalkError::Library)?.members);
    }
    Ok(())
}
