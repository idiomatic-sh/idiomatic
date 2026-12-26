//! Lazy CFG reachability and region-scoped `FlowRegion` projection with sound `try ... finally` cleanup edges.

use super::super::constants::EMPTY;
use super::super::schemas;
use super::super::types::{
    BlockIdx, CleanupTarget, CopyKey, CopyMode, FlowEdges, LocalBlockIdx, NodeForm,
};
use oxc_ast::AstKind;
use oxc_cfg::graph::visit::EdgeRef as _;
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, InstructionKind, ReturnInstructionKind,
};
use oxc_semantic::{AstNodes, NodeId, Semantic};
use oxc_span::GetSpan as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEdge, FlowEnd, FlowRegion, FlowSite,
};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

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

/// Trace executable CFG blocks, respecting infinite loops without breaks.
pub(in super::super) fn reachable_blocks(semantic: &Semantic<'_>) -> Result<Vec<Flag>, WalkError> {
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    let nodes = semantic.nodes();
    let mut pending = Vec::with_capacity(32);
    pending.push(nodes.cfg_id(nodes.program().node_id.get()));
    let mut reached = vec![Flag::Lowered; graph.node_count()];
    let mut always_taken = vec![Flag::Lowered; graph.node_count()];
    for block in graph.node_indices() {
        for edge in graph.edges(block) {
            match edge.weight() {
                EdgeType::NewFunction => pending.push(edge.target()),
                EdgeType::Backedge => {
                    let header = edge.target();
                    for cond in [header, block] {
                        if is_always_taken_condition(cfg, nodes, header, cond) == Flag::Raised
                            && let Some(slot) = always_taken.get_mut(cond.index())
                        {
                            *slot = Flag::Raised;
                        }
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
    }
    while let Some(block) = pending.pop() {
        let flag = reached.get_mut(block.index()).ok_or(WalkError::Library)?;
        if *flag == Flag::Raised || cfg.basic_block(block).is_unreachable() {
            continue;
        }
        *flag = Flag::Raised;
        let skip_normal = always_taken
            .get(block.index())
            .copied()
            .unwrap_or(Flag::Lowered)
            == Flag::Raised;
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
        for edge in graph.edges(blk) {
            match edge.weight() {
                EdgeType::Normal
                | EdgeType::Jump
                | EdgeType::Backedge
                | EdgeType::Join
                | EdgeType::Error(ErrorEdgeKind::Explicit) => work.push(edge.target()),
                EdgeType::Finalize => {
                    has_finalize = Flag::Raised;
                    if let CleanupTarget::Present(body) = cleanup_body(cfg, blk) {
                        work.push(body);
                    }
                }
                EdgeType::Unreachable
                | EdgeType::NewFunction
                | EdgeType::Error(ErrorEdgeKind::Implicit) => {}
            }
        }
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
        let map = collect_subtree_cleanup_regions(cfg, nodes, owner_id)?;
        for (&body, &after) in &map {
            for idx in body.index()..=after.index() {
                work.push(BlockNodeId::new(idx));
            }
        }
        let snapshot: Vec<BlockIdx> = seen.iter().copied().collect();
        for blk_idx in snapshot {
            let blk = BlockNodeId::new(blk_idx.0);
            if matches!(cleanup_body(cfg, blk), CleanupTarget::Present(_)) {
                for edge in graph.edges(blk) {
                    if matches!(edge.weight(), EdgeType::Unreachable) {
                        work.push(edge.target());
                    }
                }
            }
        }
        if drain_region_worklist(cfg, &mut work, &mut seen) == Flag::Raised {
            // Additional cleanup edges discovered while expanding finally subgraphs.
        }
        map
    } else {
        BTreeMap::new()
    };

    let native_blocks: Vec<BlockIdx> = seen.into_iter().collect();
    let block_map: HashMap<BlockIdx, LocalBlockIdx> = native_blocks
        .iter()
        .enumerate()
        .map(|(local, &orig)| (orig, LocalBlockIdx(local)))
        .collect();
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

    let copies = wire_region_edges(cfg, &native_blocks, &block_map, &regions, &mut output)?;
    let origins = if copies.is_empty() {
        Vec::new()
    } else {
        link_region_copies(
            cfg,
            &native_blocks,
            &block_map,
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

/// Pair each `try ... finally` inside `owner_id`'s preorder subtree with its continuation block.
fn collect_subtree_cleanup_regions(
    cfg: &ControlFlowGraph,
    nodes: &AstNodes<'_>,
    owner_id: NodeId,
) -> Result<BTreeMap<BlockNodeId, BlockNodeId>, WalkError> {
    let mut bodies = BTreeMap::new();
    let start_idx = owner_id.index();
    for idx in start_idx..nodes.len() {
        let nid = NodeId::from_usize(idx);
        if idx > start_idx && nodes.parent_id(nid).index() < start_idx {
            break;
        }
        if let AstKind::TryStatement(stmt) = nodes.kind(nid)
            && let Some(fin) = &stmt.finalizer
        {
            bodies.extend(core::iter::once((
                nodes.cfg_id(stmt.block.node_id.get()),
                nodes.cfg_id(fin.node_id.get()),
            )));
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
            regions.extend(core::iter::once((body, exit.target())));
        }
    }
    Ok(regions)
}

/// Determine whether a block's cleanup continuation ends in an empty implicit return.
fn interrupted_mode(
    output: &FileFlow,
    block_map: &HashMap<BlockIdx, LocalBlockIdx>,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    body: BlockNodeId,
) -> Result<CopyMode, WalkError> {
    let after = regions.get(&body).ok_or(WalkError::Library)?;
    let local_after = block_map
        .get(&BlockIdx(after.index()))
        .ok_or(WalkError::Library)?
        .0;
    let next = output.blocks.get(local_after).ok_or(WalkError::Library)?;
    Ok(
        if next.end == FlowEnd::Implicit && next.instructions.is_empty() {
            CopyMode::Interrupted
        } else {
            CopyMode::UncaughtThrow
        },
    )
}

/// Shared context for wiring region CFG edges and `try ... finally` cleanup copies.
struct RegionWireCtx<'a> {
    /// Source Oxc control-flow graph.
    cfg: &'a ControlFlowGraph,
    /// Native block index to region-local block index map.
    block_map: &'a HashMap<BlockIdx, LocalBlockIdx>,
    /// Cleanup `finally` entry-to-after block boundaries.
    regions: &'a BTreeMap<BlockNodeId, BlockNodeId>,
    /// Projected `FileFlow` being constructed.
    output: &'a mut FileFlow,
    /// Memoized cloned `finally` regions keyed by `(mode, body)`.
    copies: BTreeMap<CopyKey, Count>,
}

/// Clone `body` through `ctx` under `mode` and return its cloned local entry index.
fn clone_via_ctx(
    ctx: &mut RegionWireCtx<'_>,
    mode: CopyMode,
    body: BlockNodeId,
) -> Result<Count, WalkError> {
    clone_region(
        ctx.output,
        ctx.block_map,
        ctx.regions,
        &mut ctx.copies,
        CopyKey { mode, body },
    )
}

/// Route a protected block's control transfers through its enclosing `finally` cleanup body.
fn route_protected_edges(
    ctx: &mut RegionWireCtx<'_>,
    orig_idx: BlockNodeId,
    local_idx: LocalBlockIdx,
    body: BlockNodeId,
    edges: &mut FlowEdges,
) -> Result<(), WalkError> {
    let end = ctx.output.blocks.get(local_idx.0).ok_or(WalkError::Library)?.end;
    let has_break_or_continue = ctx.cfg.basic_block(orig_idx).instructions().iter().any(|inst| {
        matches!(
            inst.kind,
            InstructionKind::Break(_) | InstructionKind::Continue(_)
        )
    });
    if has_break_or_continue {
        let current = std::mem::take(&mut edges.0);
        for (edge_kind, target_local) in current {
            let orig_target = output_orig_for_local(ctx.block_map, LocalBlockIdx(target_local.0))?;
            if cleanup_body(ctx.cfg, BlockNodeId::new(orig_target.0))
                == CleanupTarget::Present(body)
            {
                edges.0.push((edge_kind, target_local));
            } else {
                let via = clone_via_ctx(ctx, CopyMode::Jump(target_local), body)?;
                edges.0.push((edge_kind, via));
            }
        }
    }
    if !edges.0.is_empty() || end == FlowEnd::Throw {
        return Ok(());
    }
    let has_unreachable = ctx
        .cfg
        .graph()
        .edges(orig_idx)
        .any(|edge| matches!(edge.weight(), EdgeType::Unreachable));
    if end == FlowEnd::Open && !has_unreachable {
        let local_body = ctx
            .block_map
            .get(&BlockIdx(body.index()))
            .ok_or(WalkError::Library)?
            .0;
        edges.0.push((FlowEdge::Control, Count(local_body)));
    } else if end == FlowEnd::Empty {
        edges
            .0
            .push((FlowEdge::Control, clone_via_ctx(ctx, CopyMode::ReturnEmpty, body)?));
    } else if end == FlowEnd::Value {
        edges
            .0
            .push((FlowEdge::Control, clone_via_ctx(ctx, CopyMode::ReturnValue, body)?));
    } else if has_break_or_continue {
        for edge in ctx.cfg.graph().edges(orig_idx) {
            if matches!(edge.weight(), EdgeType::Unreachable)
                && cleanup_body(ctx.cfg, edge.target()) != CleanupTarget::Present(body)
                && let Some(&target_local) = ctx.block_map.get(&BlockIdx(edge.target().index()))
            {
                let to = clone_via_ctx(ctx, CopyMode::Jump(Count(target_local.0)), body)?;
                edges.0.push((FlowEdge::Control, to));
            }
        }
    } else {
        edges
            .0
            .push((FlowEdge::Control, clone_via_ctx(ctx, CopyMode::ReturnValue, body)?));
    }
    Ok(())
}

/// Invert `block_map` for rare protected break/continue routing inside `try ... finally`.
fn output_orig_for_local(
    block_map: &HashMap<BlockIdx, LocalBlockIdx>,
    local: LocalBlockIdx,
) -> Result<BlockIdx, WalkError> {
    block_map
        .iter()
        .find_map(|(&orig, &loc)| (loc == local).then_some(orig))
        .ok_or(WalkError::Library)
}

/// Wire CFG normal and exception edges across region blocks and allocate cleanup copies.
fn wire_region_edges(
    cfg: &ControlFlowGraph,
    native_blocks: &[BlockIdx],
    block_map: &HashMap<BlockIdx, LocalBlockIdx>,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    output: &mut FileFlow,
) -> Result<BTreeMap<CopyKey, Count>, WalkError> {
    let mut ctx = RegionWireCtx {
        cfg,
        block_map,
        regions,
        output,
        copies: BTreeMap::new(),
    };
    for (local_idx, &orig) in native_blocks.iter().enumerate() {
        let idx = BlockNodeId::new(orig.0);
        let mut edges = FlowEdges::default();
        let end = ctx.output.blocks.get(local_idx).ok_or(WalkError::Library)?.end;
        if end == FlowEnd::Open {
            for edge in ctx.cfg.graph().edges(idx) {
                if matches!(
                    edge.weight(),
                    EdgeType::Normal | EdgeType::Jump | EdgeType::Backedge | EdgeType::Join
                ) && let Some(&target_local) = ctx.block_map.get(&BlockIdx(edge.target().index()))
                {
                    edges.0.push((FlowEdge::Control, Count(target_local.0)));
                }
            }
        }
        let catch = ctx
            .cfg
            .graph()
            .edges(idx)
            .find(|edge| matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit)))
            .map(|edge| edge.target());
        let mut exc = catch.and_then(|target| {
            ctx.block_map
                .get(&BlockIdx(target.index()))
                .copied()
                .map(|loc| Count(loc.0))
        });
        if !ctx.regions.is_empty()
            && let CleanupTarget::Present(body) = cleanup_body(ctx.cfg, idx)
            && ctx.regions.contains_key(&body)
        {
            let had_edges = !edges.0.is_empty();
            route_protected_edges(&mut ctx, idx, LocalBlockIdx(local_idx), body, &mut edges)?;
            let body_catch = ctx
                .cfg
                .graph()
                .edges(body)
                .find(|edge| matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit)))
                .map(|edge| edge.target());
            if catch == body_catch {
                let mode = if catch.is_some() || end == FlowEnd::Throw {
                    CopyMode::CaughtThrow
                } else if had_edges {
                    interrupted_mode(ctx.output, ctx.block_map, ctx.regions, body)?
                } else {
                    CopyMode::UncaughtThrow
                };
                exc = Some(clone_region(
                    ctx.output,
                    ctx.block_map,
                    ctx.regions,
                    &mut ctx.copies,
                    CopyKey { mode, body },
                )?);
            }
        }
        if let Some(target) = exc {
            edges.0.push((FlowEdge::Exception, target));
        }
        ctx.output
            .blocks
            .get_mut(local_idx)
            .ok_or(WalkError::Library)?
            .edges = edges.0;
    }
    Ok(ctx.copies)
}

/// Retarget edges inside cloned `finally` cleanup blocks and record each copy's local origin block.
fn link_region_copies(
    cfg: &ControlFlowGraph,
    native_blocks: &[BlockIdx],
    block_map: &HashMap<BlockIdx, LocalBlockIdx>,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    copies: BTreeMap<CopyKey, Count>,
    output: &mut FileFlow,
) -> Result<Vec<Count>, WalkError> {
    let native = native_blocks.len();
    let mut origins = vec![Count(0); output.blocks.len() - native];
    for (CopyKey { mode, body }, entry) in copies {
        let after = regions.get(&body).ok_or(WalkError::Library)?.index();
        let local_body = block_map
            .get(&BlockIdx(body.index()))
            .ok_or(WalkError::Library)?
            .0;
        let len = after.saturating_sub(body.index());
        let local_after = block_map
            .get(&BlockIdx(after))
            .ok_or(WalkError::Library)?
            .0;
        let body_catch = cfg
            .graph()
            .edges(body)
            .find(|edge| matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit)))
            .and_then(|edge| block_map.get(&BlockIdx(edge.target().index())).copied());
        for off in 0..len {
            let src = local_body + off;
            let mut edges = output
                .blocks
                .get(src)
                .ok_or(WalkError::Library)?
                .edges
                .clone();
            edges.retain_mut(|(_, target)| {
                if (local_body..local_body + len).contains(&target.0) {
                    *target = Count(entry.0 + target.0 - local_body);
                    return true;
                }
                if target.0 == local_after {
                    if let CopyMode::Jump(dest) = mode {
                        *target = dest;
                        return true;
                    }
                    if mode == CopyMode::CaughtThrow
                        && let Some(catch_block) = body_catch
                    {
                        *target = Count(catch_block.0);
                    } else {
                        return false;
                    }
                }
                true
            });
            let dst = entry.0 + off;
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
fn cleanup_body(cfg: &ControlFlowGraph, block: BlockNodeId) -> CleanupTarget {
    let Some(harness) = cfg
        .graph()
        .edges(block)
        .find(|edge| matches!(edge.weight(), EdgeType::Finalize))
    else {
        return CleanupTarget::Absent;
    };
    match cfg
        .graph()
        .edges(harness.target())
        .find(|edge| matches!(edge.weight(), EdgeType::Normal))
    {
        Some(edge) => CleanupTarget::Present(edge.target()),
        None => CleanupTarget::Absent,
    }
}

/// Clone a `finally` region once per transfer mode.
fn clone_region(
    output: &mut FileFlow,
    block_map: &HashMap<BlockIdx, LocalBlockIdx>,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    copies: &mut BTreeMap<CopyKey, Count>,
    key: CopyKey,
) -> Result<Count, WalkError> {
    match copies.entry(key) {
        Entry::Occupied(slot) => Ok(*slot.get()),
        Entry::Vacant(slot) => {
            let after = regions.get(&key.body).ok_or(WalkError::Library)?;
            let local_body = block_map
                .get(&BlockIdx(key.body.index()))
                .ok_or(WalkError::Library)?
                .0;
            let len = after.index().saturating_sub(key.body.index());
            let idx = Count(output.blocks.len());
            output
                .blocks
                .extend_from_within(local_body..(local_body + len));
            Ok(*slot.insert(idx))
        }
    }
}

/// Populate `FileFlow::sites` and block member lists strictly over `owner_id`'s preorder subtree.
fn populate_region_sites(
    nodes: &AstNodes<'_>,
    owner_id: NodeId,
    block_map: &HashMap<BlockIdx, LocalBlockIdx>,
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
                let op = if let AstKind::LogicalExpression(expr) = node_kind {
                    expr.operator.as_str()
                } else if let AstKind::BinaryExpression(expr) = node_kind {
                    expr.operator.as_str()
                } else {
                    EMPTY
                };
                (emitted.into(), schemas::byte_span(node.span()), op, ord)
            }
            NodeForm::Transparent => (
                EMPTY,
                ByteSpan {
                    start: Offset(0),
                    end: Offset(0),
                },
                EMPTY,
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
