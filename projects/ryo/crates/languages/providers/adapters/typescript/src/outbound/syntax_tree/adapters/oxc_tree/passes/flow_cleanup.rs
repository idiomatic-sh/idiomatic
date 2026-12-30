//! `try ... finally` cleanup-region discovery, edge routing, and cloned-block linking for `FlowRegion`.

use super::super::types::{
    BlockIdx, CleanupTarget, CleanupTransfer, CopyKey, FlowEdges, LocalBlockIdx,
};
use oxc_ast::AstKind;
use oxc_cfg::graph::visit::EdgeRef as _;
use oxc_cfg::{BlockNodeId, ControlFlowGraph, EdgeType, InstructionKind};
use oxc_semantic::{AstNodes, NodeId};
use rustc_hash::{FxBuildHasher, FxHashMap};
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

/// Precomputed per-block cleanup metadata avoiding linear scans inside wiring loops.
#[derive(Clone, Copy)]
struct NativeBlockMeta {
    /// Whether the native block contains any `Break` or `Continue` instruction.
    has_break_or_continue: Flag,
    /// Whether the native block has any outgoing `EdgeType::Unreachable` edge.
    has_unreachable: Flag,
    /// Enclosing `finally` cleanup body attached to this native block, if any.
    cleanup: CleanupTarget,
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
    /// Precomputed per-native-block metadata aligned with `native_blocks`.
    meta: Vec<NativeBlockMeta>,
    /// Precomputed `Finalize` -> `Normal` cleanup target map across the CFG.
    cleanup_by_block: FxHashMap<BlockNodeId, BlockNodeId>,
    /// Projected `FileFlow` being constructed.
    output: &'a mut FileFlow,
    /// Memoized cloned `finally` regions keyed by `(transfer, body)`.
    copies: BTreeMap<CopyKey, Count>,
    /// Reusable outgoing edge buffer swapped per block.
    edges: FlowEdges,
}

impl RegionWireCtx<'_> {
    /// Clone a `finally` region once per control-flow transfer.
    fn clone_region(&mut self, key: CopyKey) -> Result<Count, WalkError> {
        match self.copies.entry(key) {
            Entry::Occupied(slot) => Ok(*slot.get()),
            Entry::Vacant(slot) => {
                let after = self.regions.get(&key.body).ok_or(WalkError::Library)?;
                let local_body = self
                    .block_map
                    .get(&BlockIdx(key.body.index()))
                    .ok_or(WalkError::Library)?
                    .0;
                let len = after.index().saturating_sub(key.body.index());
                let idx = Count(self.output.blocks.len());
                self.output
                    .blocks
                    .extend_from_within(local_body..(local_body + len));
                Ok(*slot.insert(idx))
            }
        }
    }

    /// Look up the precomputed `finally` cleanup body attached to `block`.
    #[inline]
    fn cleanup_of(&self, block: BlockNodeId) -> CleanupTarget {
        match self.cleanup_by_block.get(&block).copied() {
            Some(body) => CleanupTarget::Present(body),
            None => CleanupTarget::Absent,
        }
    }

    /// Clone `body` for an interrupted fallthrough (or uncaught throw when continuation is non-empty).
    fn clone_interrupted_or_uncaught(&mut self, body: BlockNodeId) -> Result<Count, WalkError> {
        let after = self.regions.get(&body).ok_or(WalkError::Library)?;
        let local_after = self
            .block_map
            .get(&BlockIdx(after.index()))
            .ok_or(WalkError::Library)?
            .0;
        let next = self
            .output
            .blocks
            .get(local_after)
            .ok_or(WalkError::Library)?;
        let transfer = if next.end == FlowEnd::Implicit && next.instructions.is_empty() {
            CleanupTransfer::Interrupted
        } else {
            CleanupTransfer::UncaughtThrow
        };
        self.clone_region(CopyKey { transfer, body })
    }

    /// Route a protected block's control transfers through its enclosing `finally` cleanup body.
    fn route_protected_edges(
        &mut self,
        orig_idx: BlockNodeId,
        local_idx: LocalBlockIdx,
        body: BlockNodeId,
    ) -> Result<(), WalkError> {
        let end = self
            .output
            .blocks
            .get(local_idx.0)
            .ok_or(WalkError::Library)?
            .end;
        let block_meta = *self.meta.get(local_idx.0).ok_or(WalkError::Library)?;
        let has_break_or_continue = block_meta.has_break_or_continue == Flag::Raised;
        if has_break_or_continue {
            let current = std::mem::take(&mut self.edges.0);
            for (edge_kind, target_local) in current {
                let orig_target = *self
                    .native_blocks
                    .get(target_local.0)
                    .ok_or(WalkError::Library)?;
                if self.cleanup_of(BlockNodeId::new(orig_target.0)) == CleanupTarget::Present(body)
                {
                    self.edges.0.push((edge_kind, target_local));
                } else {
                    let via = self.clone_region(CopyKey {
                        transfer: CleanupTransfer::Jump(target_local),
                        body,
                    })?;
                    self.edges.0.push((edge_kind, via));
                }
            }
        }
        if !self.edges.0.is_empty() || end == FlowEnd::Throw {
            return Ok(());
        }
        let has_unreachable = block_meta.has_unreachable == Flag::Raised;
        if end == FlowEnd::Open && !has_unreachable {
            let local_body = self
                .block_map
                .get(&BlockIdx(body.index()))
                .ok_or(WalkError::Library)?
                .0;
            self.edges.0.push((FlowEdge::Control, Count(local_body)));
        } else if end == FlowEnd::Empty {
            let to = self.clone_region(CopyKey {
                transfer: CleanupTransfer::ReturnEmpty,
                body,
            })?;
            self.edges.0.push((FlowEdge::Control, to));
        } else if end == FlowEnd::Value {
            let to = self.clone_region(CopyKey {
                transfer: CleanupTransfer::ReturnValue,
                body,
            })?;
            self.edges.0.push((FlowEdge::Control, to));
        } else if has_break_or_continue {
            for edge in self.cfg.graph().edges(orig_idx) {
                if matches!(edge.weight(), EdgeType::Unreachable)
                    && self.cleanup_of(edge.target()) != CleanupTarget::Present(body)
                    && let Some(&target_local) =
                        self.block_map.get(&BlockIdx(edge.target().index()))
                {
                    let to = self.clone_region(CopyKey {
                        transfer: CleanupTransfer::Jump(Count(target_local.0)),
                        body,
                    })?;
                    self.edges.0.push((FlowEdge::Control, to));
                }
            }
        } else {
            let to = self.clone_region(CopyKey {
                transfer: CleanupTransfer::ReturnValue,
                body,
            })?;
            self.edges.0.push((FlowEdge::Control, to));
        }
        Ok(())
    }
}

/// Precompute `Finalize -> Normal` cleanup bodies across `cfg` in one linear edge pass.
fn build_cleanup_map(cfg: &ControlFlowGraph) -> FxHashMap<BlockNodeId, BlockNodeId> {
    let mut harness_to_body: FxHashMap<BlockNodeId, BlockNodeId> =
        FxHashMap::with_hasher(FxBuildHasher);
    let mut finalize_edges: Vec<(BlockNodeId, BlockNodeId)> = Vec::with_capacity(8);
    for edge in cfg.graph().edge_references() {
        match edge.weight() {
            EdgeType::Finalize => finalize_edges.push((edge.source(), edge.target())),
            EdgeType::Normal => {
                if !harness_to_body.contains_key(&edge.source()) {
                    harness_to_body.extend([(edge.source(), edge.target())]);
                }
            }
            EdgeType::Jump
            | EdgeType::Backedge
            | EdgeType::Join
            | EdgeType::Error(_)
            | EdgeType::Unreachable
            | EdgeType::NewFunction => {}
        }
    }
    let mut cleanup_by_block: FxHashMap<BlockNodeId, BlockNodeId> =
        FxHashMap::with_capacity_and_hasher(finalize_edges.len(), FxBuildHasher);
    for (src, harness) in finalize_edges {
        if let Some(&body) = harness_to_body.get(&harness)
            && !cleanup_by_block.contains_key(&src)
        {
            cleanup_by_block.extend([(src, body)]);
        }
    }
    cleanup_by_block
}

/// Precompute per-block cleanup targets and control-flow flags for `native_blocks`.
fn build_native_block_meta(
    cfg: &ControlFlowGraph,
    native_blocks: &[BlockIdx],
    cleanup_by_block: &FxHashMap<BlockNodeId, BlockNodeId>,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
) -> Vec<NativeBlockMeta> {
    let mut meta = vec![
        NativeBlockMeta {
            has_break_or_continue: Flag::Lowered,
            has_unreachable: Flag::Lowered,
            cleanup: CleanupTarget::Absent,
        };
        native_blocks.len()
    ];
    if regions.is_empty() {
        return meta;
    }
    for (local_idx, &orig) in native_blocks.iter().enumerate() {
        let idx = BlockNodeId::new(orig.0);
        if let Some(&body) = cleanup_by_block.get(&idx)
            && let Some(slot) = meta.get_mut(local_idx)
        {
            slot.cleanup = CleanupTarget::Present(body);
        }
    }
    for (local_idx, inst) in native_blocks
        .iter()
        .enumerate()
        .flat_map(|(local_idx, &orig)| {
            cfg.basic_block(BlockNodeId::new(orig.0))
                .instructions()
                .iter()
                .map(move |inst| (local_idx, inst))
        })
    {
        if matches!(
            inst.kind,
            InstructionKind::Break(_) | InstructionKind::Continue(_)
        ) && let Some(slot) = meta.get_mut(local_idx)
        {
            slot.has_break_or_continue = Flag::Raised;
        }
    }
    for (local_idx, edge) in native_blocks
        .iter()
        .enumerate()
        .flat_map(|(local_idx, &orig)| {
            cfg.graph()
                .edges(BlockNodeId::new(orig.0))
                .map(move |edge| (local_idx, edge))
        })
    {
        if matches!(edge.weight(), EdgeType::Unreachable)
            && let Some(slot) = meta.get_mut(local_idx)
        {
            slot.has_unreachable = Flag::Raised;
        }
    }
    meta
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
    let cleanup_by_block = if regions.is_empty() {
        FxHashMap::with_hasher(FxBuildHasher)
    } else {
        build_cleanup_map(cfg)
    };
    let meta = build_native_block_meta(cfg, native_blocks, &cleanup_by_block, regions);
    let mut ctx = RegionWireCtx {
        cfg,
        native_blocks,
        block_map,
        regions,
        meta,
        cleanup_by_block,
        output,
        copies: BTreeMap::new(),
        edges: FlowEdges(Vec::new()),
    };
    for (local_idx, &orig) in native_blocks.iter().enumerate() {
        let idx = BlockNodeId::new(orig.0);
        ctx.edges.0 = std::mem::take(
            &mut ctx
                .output
                .blocks
                .get_mut(local_idx)
                .ok_or(WalkError::Library)?
                .edges,
        );
        let end = ctx
            .output
            .blocks
            .get(local_idx)
            .ok_or(WalkError::Library)?
            .end;
        if end == FlowEnd::Open {
            ctx.edges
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
        let block_cleanup = if let Some(slot) = ctx.meta.get(local_idx) {
            slot.cleanup
        } else {
            CleanupTarget::Absent
        };
        if !ctx.regions.is_empty()
            && let CleanupTarget::Present(body) = block_cleanup
            && ctx.regions.contains_key(&body)
        {
            let had_edges = !ctx.edges.0.is_empty();
            ctx.route_protected_edges(idx, LocalBlockIdx(local_idx), body)?;
            let body_catch = explicit_catch.get(&BlockIdx(body.index())).copied();
            if catch == body_catch {
                let cloned = if catch.is_some() || end == FlowEnd::Throw {
                    ctx.clone_region(CopyKey {
                        transfer: CleanupTransfer::CaughtThrow,
                        body,
                    })?
                } else if had_edges {
                    ctx.clone_interrupted_or_uncaught(body)?
                } else {
                    ctx.clone_region(CopyKey {
                        transfer: CleanupTransfer::UncaughtThrow,
                        body,
                    })?
                };
                exc = Some(cloned);
            }
        }
        if let Some(target) = exc {
            ctx.edges.0.push((FlowEdge::Exception, target));
        }
        ctx.output
            .blocks
            .get_mut(local_idx)
            .ok_or(WalkError::Library)?
            .edges = std::mem::take(&mut ctx.edges.0);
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

/// Block count of one cloned `finally` cleanup region.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct RegionLen(usize);

/// Pre-validated region bounds for flattening cloned `finally` block linking.
#[derive(Clone, Copy)]
struct CopySpan {
    /// Control-flow transfer represented by this copy.
    transfer: CleanupTransfer,
    /// Region-local start block of the original `finally` body.
    local_body: LocalBlockIdx,
    /// Number of blocks in the `finally` body.
    len: RegionLen,
    /// Region-local continuation block after `finally`.
    local_after: LocalBlockIdx,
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
        let local_body = *block_map
            .get(&BlockIdx(body.index()))
            .ok_or(WalkError::Library)?;
        let len = RegionLen(after.saturating_sub(body.index()));
        let local_after = *block_map.get(&BlockIdx(after)).ok_or(WalkError::Library)?;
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
        .flat_map(|span| (0..span.len.0).map(move |off| (span, off)))
    {
        let src = span.local_body.0 + off;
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
                    if (span.local_body.0..span.local_body.0 + span.len.0).contains(&target.0) {
                        target = Count(span.entry.0 + target.0 - span.local_body.0);
                    } else if target.0 == span.local_after.0 {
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
