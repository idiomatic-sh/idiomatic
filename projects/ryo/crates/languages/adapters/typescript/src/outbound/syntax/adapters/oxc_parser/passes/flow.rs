//! Project the live Oxc CFG onto positions assigned during the syntax walk.
use super::SyntaxOxcPassReader;
use crate::domain::file_view::types::FlowFacts;
use oxc_ast::AstKind;
use oxc_cfg::graph::visit::{Control, DfsEvent, EdgeRef as _};
use oxc_cfg::graph::{Direction, visit};
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, EvalConstConditionResult, Instruction,
    InstructionKind, IterationInstructionKind, LabeledInstruction, ReturnInstructionKind,
};
use oxc_semantic::{AstNodes, Semantic};

use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::flow::types::BlockNumber;
use ryo_language::author::concepts::flow::types::EdgeOrdinal;
use ryo_language::author::concepts::flow::types::FlowBlockFact;
use ryo_language::author::concepts::flow::types::FlowEdgeFact;
use ryo_language::author::concepts::flow::types::FlowEdgeKind;
use ryo_language::author::concepts::flow::types::FlowMemberFact;
use ryo_language::author::concepts::flow::types::FlowStepFact;
use ryo_language::author::concepts::flow::types::FlowStepKind;
use ryo_language::author::concepts::flow::types::StepOrdinal;

/// Populates CFG blocks and edges directly onto `out` without node-position remapping or
/// intermediate draft buffering. `live` is the reach of control once a loop whose test is the
/// literal `true` exits only through a break, as oxlint's walk finds it with oxc's
/// `is_infinite_loop_start`.
fn graph_facts(semantic: &Semantic<'_>, out: &mut FlowFacts) {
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
        let _: Control<()> = visit::set_depth_first_search(graph, starts, |event| match event {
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

/// Project graph facts against the writer's absolute node ids.
pub(in super::super) trait OxcGraphCollectionServicePort {
    /// Populate all CFG relations without another parse.
    fn project_graph(
        &self,
        semantic: &Semantic<'_>,
        positions: &[Option<Position>],
        out: &mut FlowFacts,
    );
}

impl<I: Instruments, T, L> OxcGraphCollectionServicePort for SyntaxOxcPassReader<'_, I, T, L> {
    /// Use Oxc block order and the positions assigned by the writer.
    fn project_graph(
        &self,
        semantic: &Semantic<'_>,
        positions: &[Option<Position>],
        out: &mut FlowFacts,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcPassReader.project_graph)
        )));
        graph_facts(semantic, out);
        if let Some(cfg) = semantic.cfg() {
            for block in cfg.graph().node_indices() {
                for (ordinal, instruction) in
                    cfg.basic_block(block).instructions().iter().enumerate()
                {
                    if let (Some(kind), Some(id)) =
                        (step_kind(instruction.kind), instruction.node_id)
                        && let Some(&Some(node)) = positions.get(id.index())
                    {
                        out.steps.push(FlowStepFact {
                            block: number(block),
                            ordinal: StepOrdinal::from(u32::try_from(ordinal).unwrap_or(u32::MAX)),
                            kind,
                            node,
                        });
                    }
                }
            }
        }
        let nodes = semantic.nodes();
        for (native, position) in nodes.iter().zip(positions) {
            if let Some(node) = *position {
                out.members.push(FlowMemberFact {
                    node,
                    block: number(nodes.cfg_id(native.id())),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
