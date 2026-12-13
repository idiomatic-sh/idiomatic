//! The control flow of the adapter: the blocks, edges and steps of the graph `oxc_semantic` builds with its `cfg` feature, and the
//! block each node is evaluated in, drafted by the parser's node ids before the semantic pass is dropped and kept in the table by
//! element position once the projection has written every element.

use super::super::arena::service::{
    clear_and_shrink_arena_scratch, clear_and_shrink_lazy_scratch, next_sibling, node_at,
    node_handle, piece_ref, return_allocator, semantic_id_of, span_of, take_allocator,
};
use super::super::constants::NO_INDEX;
use super::super::semantics::service::collect_semantics;
use super::super::types::OxcPasses;
use super::super::types::{
    DraftStep, FlatArena, FlowDraft, NodeIndex, OxcWalkScratch, PieceHandle, PieceRef,
    WrittenNodePosition,
};
use crate::domain::file_view::types::{FlowFacts, RedeclarationFact, ReferenceFact, SemanticFacts};
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::{FlowInput, SiblingHandle};
use oxc_ast::AstKind;
use oxc_cfg::graph::Direction;
use oxc_cfg::graph::visit::{Control, DfsEvent, EdgeRef as _, set_depth_first_search};
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, EvalConstConditionResult, Instruction,
    InstructionKind, IterationInstructionKind, LabeledInstruction, ReturnInstructionKind,
};
use oxc_semantic::{AstNodes, Semantic};
use ryo_language::{
    BlockNumber, Count, EdgeOrdinal, FileTree, Flag, FlowBlockFact, FlowEdgeFact, FlowEdgeKind,
    FlowMemberFact, FlowStepFact, FlowStepKind, Position, StepOrdinal, TreeRead as _,
};

/// Populates CFG blocks and edges directly onto `out` without node-position remapping or
/// intermediate draft buffering. `live` is the reach of control once a loop whose test is the
/// literal `true` exits only through a break, as oxlint's walk finds it with oxc's
/// `is_infinite_loop_start`.
fn collect_flow_graph(semantic: &Semantic<'_>, out: &mut FlowFacts) {
    out.blocks.clear();
    out.edges.clear();
    let Some(cfg) = semantic.cfg() else {
        return;
    };
    let graph = cfg.graph();
    let block_count = graph.node_count();
    out.blocks.reserve(block_count);
    let mut reachable = Vec::with_capacity(block_count);
    for block in graph.node_indices() {
        let block_reachable = if cfg.basic_block(block).is_unreachable() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        reachable.push(block_reachable);
        let ends = cfg
            .basic_block(block)
            .instructions()
            .iter()
            .any(|instruction| matches!(instruction.kind, InstructionKind::ImplicitReturn));
        out.blocks.push(FlowBlockFact {
            reachable: block_reachable,
            live: Flag::Lowered,
            implicit_return: if ends { Flag::Raised } else { Flag::Lowered },
        });
    }
    let live = live_blocks(semantic.nodes(), cfg, reachable);
    for (block, block_live) in out.blocks.iter_mut().zip(live) {
        block.live = block_live;
    }
    // oxc's walks follow a block's edges in the order `edges_directed` lists them: each edge's ordinal is its place there.
    let mut ordinals = vec![EdgeOrdinal::from(0_u32); graph.edge_count()];
    for block in graph.node_indices() {
        for (edge, place) in graph.edges_directed(block, Direction::Outgoing).zip(0..) {
            if let Some(ordinal) = ordinals.get_mut(edge.id().index()) {
                *ordinal = EdgeOrdinal::from(place);
            }
        }
    }
    out.edges.reserve(graph.edge_count());
    out.edges.extend(graph.edge_references().map(|edge| {
        FlowEdgeFact {
            source: number(edge.source()),
            target: number(edge.target()),
            kind: edge_kind(edge.weight()),
            ordinal: ordinals
                .get(edge.id().index())
                .copied()
                .unwrap_or(EdgeOrdinal::from(0_u32)),
        }
    }));
}

/// Drafts node-keyed CFG steps and per-node block memberships by parser `NodeId` prior to
/// `FileTree` position translation.
pub(in super::super) fn draft_flow_nodes(semantic: &Semantic<'_>, draft: &mut FlowDraft) {
    let Some(cfg) = semantic.cfg() else {
        return;
    };
    let graph = cfg.graph();
    for block in graph.node_indices() {
        let instructions = cfg.basic_block(block).instructions();
        for (ordinal, instruction) in instructions.iter().enumerate() {
            if let (Some(kind), Some(node)) = (step_kind(instruction.kind), instruction.node_id) {
                draft.cfg_steps.push(DraftStep {
                    step: FlowStepFact {
                        block: number(block),
                        ordinal: StepOrdinal::from(u32::try_from(ordinal).unwrap_or(u32::MAX)),
                        kind,
                        node: Position::from(0_u32),
                    },
                    node,
                });
            }
        }
    }
    let nodes = semantic.nodes();
    draft.node_blocks.reserve(nodes.len());
    draft
        .node_blocks
        .extend(nodes.iter().map(|node| number(nodes.cfg_id(node.id()))));
}

/// Whether control reaches each block, by block index, from oxc's own mark `reachable`: lowered where it is, and for every block after a loop
/// whose test is the literal `true` that only an edge from inside the loop leads to. Ported from oxlint 1.76.0's
/// `effective_unreachable_blocks` (`oxc_linter/src/utils/control_flow.rs`), each of its `unreachable` marks the lowered flag here;
/// the answer depends on its walk order, which this keeps by calling the same `oxc_cfg` walk. `oxc_linter` is not published.
fn live_blocks(nodes: &AstNodes<'_>, cfg: &ControlFlowGraph, reachable: Vec<Flag>) -> Vec<Flag> {
    let graph = cfg.graph();
    let mut live = reachable;
    let mut infinite_loops = Vec::new();
    for node in graph.node_indices() {
        if live.get(node.index()) == Some(&Flag::Raised)
            && let Some(found) = cfg
                .is_infinite_loop_start(node, |instruction| constant_condition(nodes, instruction))
        {
            infinite_loops.push(found);
        }
    }
    for (_, end) in infinite_loops {
        let starts: Vec<BlockNodeId> = graph
            .edges_directed(end, Direction::Outgoing)
            .filter(|edge| matches!(edge.weight(), EdgeType::Normal))
            .map(|edge| edge.target())
            .collect();
        let _: Control<()> = set_depth_first_search(graph, starts, |event| match event {
            DfsEvent::Discover(node, _) => {
                let kept = graph.edges_directed(node, Direction::Incoming).any(|edge| {
                    keeps_reach(cfg, &live, end, edge.source(), edge.weight()) == Flag::Raised
                });
                if kept {
                    Control::Prune
                } else {
                    if let Some(slot) = live.get_mut(node.index()) {
                        *slot = Flag::Lowered;
                    }
                    Control::Continue
                }
            }
            DfsEvent::TreeEdge(..)
            | DfsEvent::BackEdge(..)
            | DfsEvent::CrossForwardEdge(..)
            | DfsEvent::Finish(..) => Control::Continue,
        });
    }
    live
}

/// Whether an edge of `kind` from `source` into a block after the loop ending at `end` keeps control reaching that block: a new
/// function, a `finally` or a `catch` always does; a fall-through or a jump from a block outside the loop that control reaches does;
/// a jump out of a block that breaks does.
fn keeps_reach(
    cfg: &ControlFlowGraph,
    live: &[Flag],
    end: BlockNodeId,
    source: BlockNodeId,
    kind: &EdgeType,
) -> Flag {
    let keeps = match kind {
        EdgeType::NewFunction | EdgeType::Finalize | EdgeType::Error(ErrorEdgeKind::Explicit) => {
            true
        }
        EdgeType::Normal | EdgeType::Jump
            if source != end && live.get(source.index()) == Some(&Flag::Raised) =>
        {
            true
        }
        EdgeType::Jump => cfg
            .basic_block(source)
            .instructions()
            .iter()
            .any(|instruction| matches!(instruction.kind, InstructionKind::Break(_))),
        EdgeType::Normal
        | EdgeType::Backedge
        | EdgeType::Error(ErrorEdgeKind::Implicit)
        | EdgeType::Unreachable
        | EdgeType::Join => false,
    };
    if keeps { Flag::Raised } else { Flag::Lowered }
}

/// What a loop's test is worth, as oxlint reads it: a boolean literal's value, any other test unknown, no test not found.
fn constant_condition(nodes: &AstNodes<'_>, instruction: &Instruction) -> EvalConstConditionResult {
    match (instruction.kind, instruction.node_id) {
        (InstructionKind::Condition, Some(id)) => {
            if let AstKind::BooleanLiteral(literal) = nodes.kind(id) {
                EvalConstConditionResult::Eval(literal.value)
            } else {
                EvalConstConditionResult::Fail
            }
        }
        _ => EvalConstConditionResult::NotFound,
    }
}

/// The kind of a step that can be an element; none for oxc's implicit return and unreachable mark, which never are.
fn step_kind(kind: InstructionKind) -> Option<FlowStepKind> {
    Some(match kind {
        InstructionKind::Statement => FlowStepKind::Statement,
        InstructionKind::Return(ReturnInstructionKind::NotImplicitUndefined) => {
            FlowStepKind::Return
        }
        InstructionKind::Return(ReturnInstructionKind::ImplicitUndefined) => {
            FlowStepKind::ReturnUndefined
        }
        InstructionKind::Break(LabeledInstruction::Unlabeled) => FlowStepKind::Break,
        InstructionKind::Break(LabeledInstruction::Labeled) => FlowStepKind::BreakLabeled,
        InstructionKind::Continue(LabeledInstruction::Unlabeled) => FlowStepKind::Continue,
        InstructionKind::Continue(LabeledInstruction::Labeled) => FlowStepKind::ContinueLabeled,
        InstructionKind::Throw => FlowStepKind::Throw,
        InstructionKind::Condition => FlowStepKind::Condition,
        InstructionKind::Iteration(IterationInstructionKind::Of) => FlowStepKind::IterationOf,
        InstructionKind::Iteration(IterationInstructionKind::In) => FlowStepKind::IterationIn,
        InstructionKind::ImplicitReturn | InstructionKind::Unreachable => return None,
    })
}

/// The kind of an edge of oxc's graph.
fn edge_kind(kind: &EdgeType) -> FlowEdgeKind {
    match kind {
        EdgeType::Normal => FlowEdgeKind::Normal,
        EdgeType::Jump => FlowEdgeKind::Jump,
        EdgeType::Backedge => FlowEdgeKind::Backedge,
        EdgeType::Join => FlowEdgeKind::Join,
        EdgeType::Finalize => FlowEdgeKind::Finalize,
        EdgeType::NewFunction => FlowEdgeKind::NewFunction,
        EdgeType::Unreachable => FlowEdgeKind::Unreachable,
        EdgeType::Error(ErrorEdgeKind::Explicit) => FlowEdgeKind::ErrorExplicit,
        EdgeType::Error(ErrorEdgeKind::Implicit) => FlowEdgeKind::ErrorImplicit,
    }
}

/// The block an oxc block id is, by its number in the file: oxc numbers its blocks densely from zero, in the order they are drafted.
fn number(block: BlockNodeId) -> BlockNumber {
    BlockNumber::from(u32::try_from(block.index()).unwrap_or(u32::MAX))
}

/// Assigns `FileTree` preorder positions from `scratch.arena`, releases arena scratch, remaps
/// drafted flow/semantic records onto `out` / `semantics_target`, and clears lazy scratch.
pub(in super::super) fn finalize_flow_positions(
    input: FlowInput<ryo_language::NameText<'_>>,
    tree: &FileTree<impl ryo_language::Instruments>,
    root: NodeIndex,
    node_count: Count,
    scratch: &mut OxcWalkScratch,
    out: &mut FlowFacts,
    semantics_target: Option<&mut SemanticFacts>,
) {
    scratch.flow_positions.0.clear();
    scratch
        .flow_positions
        .0
        .resize(usize::from(node_count), WrittenNodePosition(NO_INDEX));
    scratch.flow_sibling.clear();
    let mut next_node = Position::from(0_u32);
    assign_flow_positions(
        &scratch.arena,
        node_handle(root),
        &mut scratch.flow_sibling,
        &mut next_node,
        &mut scratch.flow_positions.0,
    );
    clear_and_shrink_arena_scratch(scratch);
    let walked_nodes = usize::try_from(u32::from(next_node)).unwrap_or(usize::MAX);
    let expected_nodes = usize::from(tree.node_count());
    debug_assert_eq!(
        walked_nodes, expected_nodes,
        "lazy CFG projection node count diverged from FileTree node_count"
    );
    if walked_nodes != expected_nodes {
        if input.scope == crate::outbound::syntax::types::FlowScope::Full {
            out.blocks.clear();
            out.edges.clear();
        }
        if let Some(sem_out) = semantics_target {
            let fallback_alloc = take_allocator(scratch);
            collect_semantics(
                input.text,
                input.dialect,
                tree,
                &fallback_alloc,
                &mut scratch.sorted_idents,
                sem_out,
            );
            return_allocator(scratch, fallback_alloc);
        }
        clear_and_shrink_lazy_scratch(scratch);
        return;
    }
    remap_flow_and_semantics(
        &scratch.flow_positions.0,
        &scratch.flow_draft,
        out,
        semantics_target,
    );
    clear_and_shrink_lazy_scratch(scratch);
}

/// Assigns exact `FileTree` preorder node positions onto `positions[sem_id]` by walking `arena` in
/// the identical `(span.start, Reverse(span.end))` child order used by `NumberedWriter`.
fn assign_flow_positions(
    arena: &FlatArena,
    handle: PieceHandle,
    sibling_buf: &mut Vec<SiblingHandle>,
    next_node: &mut Position,
    positions: &mut [WrittenNodePosition],
) {
    let Some(PieceRef::Node(node_idx)) = piece_ref(handle) else {
        return;
    };
    let Some(&node) = node_at(arena, node_idx) else {
        return;
    };
    if !matches!(node.kind, Kind::Node(_)) {
        return;
    }
    let current = u32::from(*next_node);
    if let Some(sem_id) = semantic_id_of(arena, node_idx)
        && let Some(slot) = positions.get_mut(usize::try_from(sem_id.0).unwrap_or(usize::MAX))
    {
        *slot = WrittenNodePosition(current);
    }
    *next_node = Position::from(current.saturating_add(1_u32));
    let base = sibling_buf.len();
    let mut cur = node.first_child;
    while cur.0 != NO_INDEX {
        sibling_buf.push(SiblingHandle(cur.0));
        cur = next_sibling(arena, cur);
    }
    if let Some(slice) = sibling_buf.get_mut(base..) {
        slice.sort_by_key(|&raw| {
            let span = span_of(arena, PieceHandle(raw.0));
            (span.start, std::cmp::Reverse(span.end))
        });
    }
    let count = sibling_buf.len().saturating_sub(base);
    for idx in 0..count {
        if let Some(&raw) = sibling_buf.get(base + idx) {
            assign_flow_positions(arena, PieceHandle(raw.0), sibling_buf, next_node, positions);
        }
    }
    sibling_buf.truncate(base);
}

/// Remaps drafted node-keyed CFG steps, memberships, and semantic facts onto finalized `FileTree`
/// positions (`out.blocks` and `out.edges` are written directly during graph collection).
fn remap_flow_and_semantics(
    positions: &[WrittenNodePosition],
    draft: &FlowDraft,
    out: &mut FlowFacts,
    semantics_target: Option<&mut SemanticFacts>,
) {
    out.steps.reserve(draft.cfg_steps.len());
    for drafted in &draft.cfg_steps {
        if let Some(&pos) = positions.get(drafted.node.index())
            && pos.0 != NO_INDEX
        {
            out.steps.push(FlowStepFact {
                node: Position::from(pos.0),
                ..drafted.step
            });
        }
    }
    out.members.reserve(draft.node_blocks.len());
    for (&pos, block) in positions.iter().zip(&draft.node_blocks) {
        if pos.0 != NO_INDEX {
            out.members.push(FlowMemberFact {
                node: Position::from(pos.0),
                block: *block,
            });
        }
    }
    if let Some(sem_out) = semantics_target {
        sem_out.references.reserve(draft.references.len());
        for drafted in &draft.references {
            if let Some(&pos) = positions.get(drafted.node.index())
                && pos.0 != NO_INDEX
            {
                sem_out.references.push(ReferenceFact {
                    at: Position::from(pos.0),
                    declaration: drafted.declaration,
                    flags: drafted.flags,
                });
            }
        }
        sem_out.redeclarations.reserve(draft.redeclarations.len());
        for drafted in &draft.redeclarations {
            if let Some(&pos) = positions.get(drafted.node.index())
                && pos.0 != NO_INDEX
            {
                sem_out.redeclarations.push(RedeclarationFact {
                    at: Position::from(pos.0),
                    first: drafted.first,
                });
            }
        }
        sem_out.references.sort_unstable_by_key(|entry| entry.at);
        sem_out
            .redeclarations
            .sort_unstable_by_key(|entry| entry.at);
    }
}

/// Project blocks and edges from an existing CFG. The enclosing `read_flow` clock includes parsing and CFG construction.
pub(in super::super) trait OxcGraphCollection {
    /// Project a completed control-flow graph into blocks and edges.
    fn project_graph(&self, semantic: &Semantic<'_>, out: &mut FlowFacts);
}

impl<I: ryo_language::Instruments, F, N, D, T> OxcGraphCollection for OxcPasses<I, F, N, D, T> {
    fn project_graph(&self, semantic: &Semantic<'_>, out: &mut FlowFacts) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OxcPasses.project_graph)
            )));
        collect_flow_graph(semantic, out);
        self.instruments.leave(mark, &[]);
    }
}
