//! The control flow of the adapter: the blocks, edges and steps of the graph `oxc_semantic` builds with its `cfg` feature, and the
//! block each node is evaluated in, drafted by the parser's node ids before the semantic pass is dropped and kept in the table by
//! element position once the projection has written every element.

use super::super::arena::scratch::ArenaScratch as _;
use super::super::arena::service::FlowArena;
use super::super::constants::NO_INDEX;
use super::super::schemas::{parse_options, source_type_of};
use super::super::semantics::service::FlowBindings;
use super::super::types::{DraftStep, FlowDraft, NodeIndex, OxcWalkScratch, WrittenNodePosition};
use crate::domain::file_view::types::{FlowFacts, RedeclarationFact, ReferenceFact, SemanticFacts};
use crate::outbound::syntax::types::{FlowInput, FlowScope, SyntaxSource};
use oxc_ast::AstKind;
use oxc_cfg::graph::Direction;
use oxc_cfg::graph::visit::{Control, DfsEvent, EdgeRef as _, set_depth_first_search};
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, EvalConstConditionResult, Instruction,
    InstructionKind, IterationInstructionKind, LabeledInstruction, ReturnInstructionKind,
};
use oxc_parser::Parser;
use oxc_semantic::{AstNodes, Semantic};
use ryo_language::{
    BlockNumber, ByteSlice, Count, EdgeOrdinal, FileTree, Flag, FlowBlockFact, FlowEdgeFact,
    FlowEdgeKind, FlowMemberFact, FlowStepFact, FlowStepKind, Position, StepOrdinal, TreeRead as _,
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
fn draft_flow_nodes(semantic: &Semantic<'_>, draft: &mut FlowDraft) {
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

/// The flow pass bound to the provider's selected instruments and collaborators.
#[derive(Clone, Debug)]
pub(crate) struct OxcFlowService<I, T, A, S> {
    /// Records this pass on the linked kit.
    instruments: I,
    /// Reads the valid UTF-8 prefix.
    trees: std::sync::Arc<T>,
    /// Access to the projected syntax arena.
    arena: A,
    /// Maps Oxc bindings to the finalized tree.
    semantics: std::sync::Arc<S>,
}

impl<I, T, A, S> OxcFlowService<I, T, A, S>
where
    I: ryo_language::Instruments,
{
    /// Bind the pass once at the provider root.
    pub(crate) const fn new(
        instruments: I,
        trees: std::sync::Arc<T>,
        arena: A,
        semantics: std::sync::Arc<S>,
    ) -> Self {
        Self {
            instruments,
            trees,
            arena,
            semantics,
        }
    }
}

impl<I: ryo_language::Instruments, T: ryo_language::Trees, A: FlowArena, S: FlowBindings>
    OxcFlowService<I, T, A, S>
{
    /// Project a completed control-flow graph into blocks and edges.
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
    /// Assigns `FileTree` preorder positions from `scratch.arena`, releases arena scratch, remaps
    /// drafted flow/semantic records onto `out` / `semantics_target`, and clears lazy scratch.
    fn finalize_flow_positions(
        &self,
        input: FlowInput<ryo_language::NameText<'_>>,
        tree: &FileTree<impl ryo_language::Instruments>,
        root: NodeIndex,
        scratch: &mut OxcWalkScratch,
        out: &mut FlowFacts,
        semantics_target: Option<&mut SemanticFacts>,
    ) {
        let next_node = self.arena.assign_positions(scratch, root);
        scratch.clear_and_shrink_arena_scratch();
        let walked_nodes = usize::try_from(u32::from(next_node)).unwrap_or(usize::MAX);
        let expected_nodes = usize::from(tree.node_count());
        debug_assert_eq!(
            walked_nodes, expected_nodes,
            "lazy CFG projection node count diverged from FileTree node_count"
        );
        if walked_nodes != expected_nodes {
            if input.scope == FlowScope::Full {
                out.blocks.clear();
                out.edges.clear();
            }
            if let Some(sem_out) = semantics_target {
                let fallback_alloc = scratch.take_allocator();
                self.semantics.collect_semantics(
                    input.text,
                    input.dialect,
                    tree,
                    &fallback_alloc,
                    &mut scratch.sorted_idents,
                    sem_out,
                );
                scratch.return_allocator(fallback_alloc);
            }
            scratch.clear_and_shrink_lazy_scratch();
            return;
        }
        remap_flow_and_semantics(
            &scratch.flow_positions.0,
            &scratch.flow_draft,
            out,
            semantics_target,
        );
        scratch.clear_and_shrink_lazy_scratch();
    }
}

/// Read graph, node and requested semantic facts together.
pub(crate) trait OxcGraphCollection {
    /// Lazily computes `oxc_semantic` CFG facts at `input.scope` (`GraphOnly` skips the second `FlatArena`).
    fn collect_flow(
        &self,
        input: FlowInput<SyntaxSource<'_>>,
        tree: &FileTree<impl ryo_language::Instruments>,
        scratch: &mut OxcWalkScratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    );
}

impl<I: ryo_language::Instruments, T: ryo_language::Trees, A: FlowArena, S: FlowBindings>
    OxcGraphCollection for OxcFlowService<I, T, A, S>
{
    /// Lazily computes `oxc_semantic` CFG facts at `input.scope` (`GraphOnly` skips the second `FlatArena`).
    fn collect_flow(
        &self,
        input: FlowInput<SyntaxSource<'_>>,
        tree: &FileTree<impl ryo_language::Instruments>,
        scratch: &mut OxcWalkScratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        let readable = self.trees.readable_text(ByteSlice::from(input.text.0)).0;
        let allocator = scratch.take_allocator();
        let parsed = Parser::new(
            &allocator,
            <&str>::from(readable),
            source_type_of(input.dialect),
        )
        .with_options(parse_options())
        .parse();
        let semantic = oxc_semantic::SemanticBuilder::new()
            .with_check_syntax_error(semantics_out.is_some())
            .with_build_nodes(true)
            .with_cfg(true)
            .build(&parsed.program);
        match input.scope {
            FlowScope::GraphOnly => {
                self.project_graph(&semantic.semantic, out);
                let populated_semantics = if let Some(sem_out) = semantics_out {
                    self.semantics.populate_semantics_from_return(
                        readable,
                        &parsed.program,
                        &semantic,
                        tree,
                        &mut scratch.sorted_idents,
                        sem_out,
                    );
                    true
                } else {
                    false
                };
                drop(semantic);
                drop(parsed);
                scratch.return_allocator(allocator);
                if populated_semantics {
                    scratch.clear_and_shrink_sorted_idents();
                }
                return;
            }
            FlowScope::Full => self.project_graph(&semantic.semantic, out),
            FlowScope::NodesOnly => {}
        }
        out.steps.clear();
        out.members.clear();
        scratch.flow_draft.cfg_steps.clear();
        scratch.flow_draft.node_blocks.clear();
        scratch.flow_draft.references.clear();
        scratch.flow_draft.redeclarations.clear();
        let mut semantics_target = semantics_out;
        if let Some(sem_out) = semantics_target.as_deref_mut() {
            self.semantics.draft_semantics_from_nodes(
                readable,
                &semantic,
                &mut scratch.flow_draft,
                sem_out,
            );
        }
        draft_flow_nodes(&semantic.semantic, &mut scratch.flow_draft);
        let node_count = Count::from(semantic.semantic.nodes().len());
        drop(semantic);
        let root = self
            .arena
            .project_flow_root(&parsed.program, node_count, scratch);
        drop(parsed);
        scratch.return_allocator(allocator);
        scratch.flow_positions.0.clear();
        scratch
            .flow_positions
            .0
            .resize(usize::from(node_count), WrittenNodePosition(NO_INDEX));
        scratch.flow_sibling.clear();
        self.finalize_flow_positions(
            FlowInput {
                text: readable,
                dialect: input.dialect,
                scope: input.scope,
            },
            tree,
            root,
            scratch,
            out,
            semantics_target,
        );
    }
}
