//! `try ... finally` cleanup-region discovery, edge routing, and cloned-block linking for `FlowRegion`.

use super::super::types::{
    BlockIdx, CleanupTarget, CleanupTransfer, CopyKey, FlowEdges, LocalBlockIdx,
};
use oxc_ast::AstKind;
use oxc_cfg::graph::visit::EdgeRef as _;
use oxc_cfg::{BlockNodeId, ControlFlowGraph, EdgeType, InstructionKind};
use oxc_semantic::{AstNodes, NodeId};
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowEdge, FlowEnd};
use ryo_language::{Count, Flag};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Pair each `try ... finally` inside `owner_id`'s preorder subtree with its continuation block.
pub(super) fn collect_subtree_cleanup_regions(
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

/// Locate the first executable block of a `finally` cleanup attached to `block`.
pub(super) fn cleanup_body(cfg: &ControlFlowGraph, block: BlockNodeId) -> CleanupTarget {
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

/// Shared context for wiring region CFG edges and `try ... finally` cleanup copies.
struct RegionWireCtx<'a> {
    /// Source Oxc control-flow graph.
    cfg: &'a ControlFlowGraph,
    /// Native block indices ordered by region-local index.
    native_blocks: &'a [BlockIdx],
    /// Native block index to region-local block index map.
    block_map: &'a FxHashMap<BlockIdx, LocalBlockIdx>,
    /// Cleanup `finally` entry-to-after block boundaries.
    regions: &'a BTreeMap<BlockNodeId, BlockNodeId>,
    /// Projected `FileFlow` being constructed.
    output: &'a mut FileFlow,
    /// Memoized cloned `finally` regions keyed by `(transfer, body)`.
    copies: BTreeMap<CopyKey, Count>,
}

/// Clone a `finally` region once per control-flow transfer.
fn clone_region(
    output: &mut FileFlow,
    block_map: &FxHashMap<BlockIdx, LocalBlockIdx>,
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

/// Clone `body` for a bare `return;` transfer through `finally`.
fn clone_return_empty(ctx: &mut RegionWireCtx<'_>, body: BlockNodeId) -> Result<Count, WalkError> {
    clone_region(
        ctx.output,
        ctx.block_map,
        ctx.regions,
        &mut ctx.copies,
        CopyKey {
            transfer: CleanupTransfer::ReturnEmpty,
            body,
        },
    )
}

/// Clone `body` for a valued `return expr;` transfer through `finally`.
fn clone_return_value(ctx: &mut RegionWireCtx<'_>, body: BlockNodeId) -> Result<Count, WalkError> {
    clone_region(
        ctx.output,
        ctx.block_map,
        ctx.regions,
        &mut ctx.copies,
        CopyKey {
            transfer: CleanupTransfer::ReturnValue,
            body,
        },
    )
}

/// Clone `body` for a `break`/`continue` jump to `target` through `finally`.
fn clone_jump_target(
    ctx: &mut RegionWireCtx<'_>,
    target: Count,
    body: BlockNodeId,
) -> Result<Count, WalkError> {
    clone_region(
        ctx.output,
        ctx.block_map,
        ctx.regions,
        &mut ctx.copies,
        CopyKey {
            transfer: CleanupTransfer::Jump(target),
            body,
        },
    )
}

/// Clone `body` for an explicit catch-handled exception transfer through `finally`.
fn clone_caught_throw(ctx: &mut RegionWireCtx<'_>, body: BlockNodeId) -> Result<Count, WalkError> {
    clone_region(
        ctx.output,
        ctx.block_map,
        ctx.regions,
        &mut ctx.copies,
        CopyKey {
            transfer: CleanupTransfer::CaughtThrow,
            body,
        },
    )
}

/// Clone `body` for an uncaught exception transfer through `finally`.
fn clone_uncaught_throw(
    ctx: &mut RegionWireCtx<'_>,
    body: BlockNodeId,
) -> Result<Count, WalkError> {
    clone_region(
        ctx.output,
        ctx.block_map,
        ctx.regions,
        &mut ctx.copies,
        CopyKey {
            transfer: CleanupTransfer::UncaughtThrow,
            body,
        },
    )
}

/// Clone `body` for an interrupted fallthrough (or uncaught throw when continuation is non-empty).
fn clone_interrupted_or_uncaught(
    ctx: &mut RegionWireCtx<'_>,
    body: BlockNodeId,
) -> Result<Count, WalkError> {
    let after = ctx.regions.get(&body).ok_or(WalkError::Library)?;
    let local_after = ctx
        .block_map
        .get(&BlockIdx(after.index()))
        .ok_or(WalkError::Library)?
        .0;
    let next = ctx
        .output
        .blocks
        .get(local_after)
        .ok_or(WalkError::Library)?;
    let transfer = if next.end == FlowEnd::Implicit && next.instructions.is_empty() {
        CleanupTransfer::Interrupted
    } else {
        CleanupTransfer::UncaughtThrow
    };
    clone_region(
        ctx.output,
        ctx.block_map,
        ctx.regions,
        &mut ctx.copies,
        CopyKey { transfer, body },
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
    let end = ctx
        .output
        .blocks
        .get(local_idx.0)
        .ok_or(WalkError::Library)?
        .end;
    let has_break_or_continue = ctx
        .cfg
        .basic_block(orig_idx)
        .instructions()
        .iter()
        .any(|inst| {
            matches!(
                inst.kind,
                InstructionKind::Break(_) | InstructionKind::Continue(_)
            )
        });
    if has_break_or_continue {
        let current = std::mem::take(&mut edges.0);
        for (edge_kind, target_local) in current {
            let orig_target = *ctx
                .native_blocks
                .get(target_local.0)
                .ok_or(WalkError::Library)?;
            if cleanup_body(ctx.cfg, BlockNodeId::new(orig_target.0))
                == CleanupTarget::Present(body)
            {
                edges.0.push((edge_kind, target_local));
            } else {
                let via = clone_jump_target(ctx, target_local, body)?;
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
            .push((FlowEdge::Control, clone_return_empty(ctx, body)?));
    } else if end == FlowEnd::Value {
        edges
            .0
            .push((FlowEdge::Control, clone_return_value(ctx, body)?));
    } else if has_break_or_continue {
        for edge in ctx.cfg.graph().edges(orig_idx) {
            if matches!(edge.weight(), EdgeType::Unreachable)
                && cleanup_body(ctx.cfg, edge.target()) != CleanupTarget::Present(body)
                && let Some(&target_local) = ctx.block_map.get(&BlockIdx(edge.target().index()))
            {
                let to = clone_jump_target(ctx, Count(target_local.0), body)?;
                edges.0.push((FlowEdge::Control, to));
            }
        }
    } else {
        edges
            .0
            .push((FlowEdge::Control, clone_return_value(ctx, body)?));
    }
    Ok(())
}

/// Allocate an empty outgoing edge buffer for one wired CFG block.
const fn empty_flow_edges() -> FlowEdges {
    FlowEdges(Vec::new())
}

/// Wire CFG normal and exception edges across region blocks and allocate cleanup copies.
pub(super) fn wire_region_edges(
    cfg: &ControlFlowGraph,
    native_blocks: &[BlockIdx],
    block_map: &FxHashMap<BlockIdx, LocalBlockIdx>,
    explicit_catch: &FxHashMap<BlockIdx, BlockNodeId>,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    output: &mut FileFlow,
) -> Result<BTreeMap<CopyKey, Count>, WalkError> {
    let mut ctx = RegionWireCtx {
        cfg,
        native_blocks,
        block_map,
        regions,
        output,
        copies: BTreeMap::new(),
    };
    for (local_idx, &orig) in native_blocks.iter().enumerate() {
        let idx = BlockNodeId::new(orig.0);
        let mut edges = empty_flow_edges();
        let end = ctx
            .output
            .blocks
            .get(local_idx)
            .ok_or(WalkError::Library)?
            .end;
        if end == FlowEnd::Open {
            edges
                .0
                .extend(ctx.cfg.graph().edges(idx).filter_map(|edge| {
                    matches!(
                        edge.weight(),
                        EdgeType::Normal | EdgeType::Jump | EdgeType::Backedge | EdgeType::Join
                    )
                    .then(|| ctx.block_map.get(&BlockIdx(edge.target().index())))
                    .flatten()
                    .map(|target_local| (FlowEdge::Control, Count(target_local.0)))
                }));
        }
        let catch = explicit_catch.get(&orig).copied();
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
            let body_catch = explicit_catch.get(&BlockIdx(body.index())).copied();
            if catch == body_catch {
                let cloned = if catch.is_some() || end == FlowEnd::Throw {
                    clone_caught_throw(&mut ctx, body)?
                } else if had_edges {
                    clone_interrupted_or_uncaught(&mut ctx, body)?
                } else {
                    clone_uncaught_throw(&mut ctx, body)?
                };
                exc = Some(cloned);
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

/// Optional region-local catch block index for a cloned `finally` region.
#[derive(Clone, Copy)]
enum LocalCatch {
    /// Cloned `finally` body has an enclosing explicit catch target.
    Present(Count),
    /// Cloned `finally` body has no enclosing explicit catch target.
    Absent,
}

/// Pre-validated region bounds for flattening cloned `finally` block linking.
#[derive(Clone, Copy)]
struct CopySpan {
    /// Control-flow transfer represented by this copy.
    transfer: CleanupTransfer,
    /// Region-local start block of the original `finally` body.
    local_body: usize,
    /// Number of blocks in the `finally` body.
    len: usize,
    /// Region-local continuation block after `finally`.
    local_after: usize,
    /// Region-local start block of the cloned copy.
    entry: Count,
    /// Optional region-local explicit catch target of the `finally` body.
    body_catch: LocalCatch,
}

/// Retarget edges inside cloned `finally` cleanup blocks and record each copy's local origin block.
pub(super) fn link_region_copies(
    native_blocks: &[BlockIdx],
    block_map: &FxHashMap<BlockIdx, LocalBlockIdx>,
    explicit_catch: &FxHashMap<BlockIdx, BlockNodeId>,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    copies: BTreeMap<CopyKey, Count>,
    output: &mut FileFlow,
) -> Result<Vec<Count>, WalkError> {
    let native = native_blocks.len();
    let mut origins = vec![Count(0); output.blocks.len() - native];
    let mut spans = Vec::with_capacity(copies.len());
    for (CopyKey { transfer, body }, entry) in copies {
        let after = regions.get(&body).ok_or(WalkError::Library)?.index();
        let local_body = block_map
            .get(&BlockIdx(body.index()))
            .ok_or(WalkError::Library)?
            .0;
        let len = after.saturating_sub(body.index());
        let local_after = block_map.get(&BlockIdx(after)).ok_or(WalkError::Library)?.0;
        let body_catch = match explicit_catch
            .get(&BlockIdx(body.index()))
            .and_then(|target| block_map.get(&BlockIdx(target.index())).copied())
        {
            Some(loc) => LocalCatch::Present(Count(loc.0)),
            None => LocalCatch::Absent,
        };
        spans.push(CopySpan {
            transfer,
            local_body,
            len,
            local_after,
            entry,
            body_catch,
        });
    }
    let (originals, cloned_blocks) = output.blocks.split_at_mut(native);
    for (span, off) in spans
        .into_iter()
        .flat_map(|span| (0..span.len).map(move |off| (span, off)))
    {
        let src = span.local_body + off;
        let dst = span.entry.0 + off;
        let dst_off = dst.checked_sub(native).ok_or(WalkError::Library)?;
        *origins.get_mut(dst_off).ok_or(WalkError::Library)? = Count(src);
        let src_edges = &originals.get(src).ok_or(WalkError::Library)?.edges;
        let blk = cloned_blocks.get_mut(dst_off).ok_or(WalkError::Library)?;
        blk.edges.clear();
        let mut has_control = Flag::Lowered;
        blk.edges.extend(
            src_edges
                .iter()
                .copied()
                .filter_map(|(edge_kind, mut target)| {
                    if (span.local_body..span.local_body + span.len).contains(&target.0) {
                        target = Count(span.entry.0 + target.0 - span.local_body);
                    } else if target.0 == span.local_after {
                        if let CleanupTransfer::Jump(dest) = span.transfer {
                            target = dest;
                        } else if span.transfer == CleanupTransfer::CaughtThrow
                            && let LocalCatch::Present(catch_block) = span.body_catch
                        {
                            target = catch_block;
                        } else {
                            return None;
                        }
                    } else {
                        // External edge targets outside this cleanup body remain unchanged.
                    }
                    if edge_kind == FlowEdge::Control {
                        has_control = Flag::Raised;
                    }
                    Some((edge_kind, target))
                }),
        );
        if has_control == Flag::Lowered {
            blk.end = match span.transfer {
                CleanupTransfer::UncaughtThrow => FlowEnd::Throw,
                CleanupTransfer::CaughtThrow if blk.end == FlowEnd::Open => FlowEnd::Throw,
                CleanupTransfer::ReturnEmpty if blk.end == FlowEnd::Open => FlowEnd::Empty,
                CleanupTransfer::ReturnValue if blk.end == FlowEnd::Open => FlowEnd::Value,
                CleanupTransfer::ReturnEmpty
                | CleanupTransfer::ReturnValue
                | CleanupTransfer::Jump(_)
                | CleanupTransfer::CaughtThrow
                | CleanupTransfer::Interrupted => blk.end,
            };
        }
    }
    Ok(origins)
}
