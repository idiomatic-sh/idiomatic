//! Project the live Oxc CFG onto positions assigned during the syntax walk.

use super::super::types::{FactMiss, NodeProjection};
use super::{NativeReader, SyntaxOxcPassReader};
use crate::domain::file_view::types::FlowFacts;
use ryo_language::walk::concepts::syntax_stream::schema::DiagnosticDemand;

use oxc_ast::AstKind;
use oxc_cfg::graph::visit::{Control, DfsEvent, EdgeRef as _};
use oxc_cfg::graph::{Direction, visit};
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, EvalConstConditionResult, Instruction,
    InstructionKind, IterationInstructionKind, LabeledInstruction, ReturnInstructionKind,
};
use oxc_semantic::AstNode;
use oxc_semantic::SemanticBuilder;
use oxc_semantic::{AstNodes, Semantic};
use ryo_language::SyntaxProperty as Property;
use ryo_language::walk::concepts::syntax_stream::schema::FactRequest;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowBlock, FlowEnd};
use ryo_language::{ByteSpan, connection::errors::WalkError};
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::btree_map::Entry;

use ryo_language::Instruments;
use ryo_language::PointName;

use ryo_language::author::concepts::flow::types::BlockNumber;
use ryo_language::author::concepts::flow::types::EdgeOrdinal;
use ryo_language::author::concepts::flow::types::FlowBlockFact;
use ryo_language::author::concepts::flow::types::FlowEdgeFact;
use ryo_language::author::concepts::flow::types::FlowMemberFact;
use ryo_language::author::concepts::flow::types::FlowStepFact;
use ryo_language::author::concepts::flow::types::FlowStepKind;
use ryo_language::author::concepts::flow::types::StepOrdinal;
use ryo_language::walk::concepts::syntax_stream::schema::FlowEdge;
use ryo_language::{Count, Flag};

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
    out.edges.extend(graph.edge_references().filter_map(|edge| {
        let kind = match edge.weight() {
            EdgeType::Normal
            | EdgeType::Jump
            | EdgeType::Backedge
            | EdgeType::Join
            | EdgeType::Finalize => FlowEdge::Control,
            EdgeType::Error(_) => FlowEdge::Exception,
            EdgeType::NewFunction | EdgeType::Unreachable => return None,
        };
        Some(FlowEdgeFact {
            source: number(edge.source()),
            target: number(edge.target()),
            kind,
            ordinal: ordinals
                .get(edge.id().index())
                .copied()
                .unwrap_or(EdgeOrdinal::from(0_u32)),
        })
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
fn step_kind(kind: InstructionKind) -> Result<FlowStepKind, InstructionKind> {
    Ok(match kind {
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
        InstructionKind::ImplicitReturn | InstructionKind::Unreachable => return Err(kind),
    })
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
        positions: &[NodeProjection],
        out: &mut FlowFacts,
    );
}

impl<I: Instruments, T, L> OxcGraphCollectionServicePort for SyntaxOxcPassReader<'_, I, T, L> {
    /// Use Oxc block order and the positions assigned by the writer.
    fn project_graph(
        &self,
        semantic: &Semantic<'_>,
        positions: &[NodeProjection],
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
                    if let (Ok(kind), Some(id)) = (step_kind(instruction.kind), instruction.node_id)
                        && let Some(&NodeProjection::Written(node)) = positions.get(id.index())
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
            if let NodeProjection::Written(node) = *position {
                out.members.push(FlowMemberFact {
                    node,
                    block: number(nodes.cfg_id(native.id())),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}

/// Successor category and dense destination.
type Successor = (FlowEdge, Count);
/// Subscription to graph reachability.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GraphDemand {
    /// Build the symbol table alone.
    Bindings,
    /// Also construct basic blocks.
    ControlFlow,
    /// Trace executable blocks in the graph.
    Reachability,
}

/// Oxc finishes each try by connecting its entry and then its continuation.
/// The second transfer is ordinary when a catch is present. Pair them while
/// both the syntax identities and the native edge insertion order are available.
fn cleanup_regions(
    nodes: &AstNodes<'_>,
    cfg: &ControlFlowGraph,
) -> Result<BTreeMap<BlockNodeId, BlockNodeId>, WalkError> {
    let mut bodies = BTreeMap::new();
    for node in nodes.iter() {
        if let AstKind::TryStatement(stmt) = node.kind()
            && let Some(cleanup) = &stmt.finalizer
        {
            let _prior = bodies.insert(
                nodes.cfg_id(stmt.block.node_id.get()),
                nodes.cfg_id(cleanup.node_id.get()),
            );
        }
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
            if !(body..exit.target()).contains(&exit.source()) {
                return Err(WalkError::Library);
            }
            let _prior = regions.insert(body, exit.target());
        }
    }
    if !bodies.is_empty() {
        return Err(WalkError::Library);
    }
    Ok(regions)
}

/// Skip the empty native harness to compare the handler scopes inside
/// and outside the protected region.
fn cleanup_body(cfg: &ControlFlowGraph, block: BlockNodeId) -> Result<BlockNodeId, EdgeType> {
    let graph = cfg.graph();
    let harness = graph
        .edges(block)
        .find(|edge| matches!(edge.weight(), EdgeType::Finalize))
        .ok_or(EdgeType::Finalize)?;
    graph
        .edges(harness.target())
        .find(|edge| matches!(edge.weight(), EdgeType::Normal))
        .map(|edge| edge.target())
        .ok_or(EdgeType::Normal)
}

/// Destination of an exceptional transfer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Handler {
    /// An enclosing catch clause.
    Caught(BlockNodeId),
    /// Propagate outside the protected region.
    Uncaught,
}
/// An explicit handler can intercept a throw. An implicit error sink cannot.
fn handler(cfg: &ControlFlowGraph, block: BlockNodeId) -> Handler {
    cfg.graph()
        .edges(block)
        .find(|edge| matches!(edge.weight(), EdgeType::Error(ErrorEdgeKind::Explicit)))
        .map_or(Handler::Uncaught, |edge| Handler::Caught(edge.target()))
}

/// The pending transfer determines where a cleanup can resume.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Continuation {
    /// A completed return bypasses the following statement.
    Return(BlockNodeId),
    /// An exception crosses this cleanup before its handler.
    Throw(BlockNodeId),
    /// The implicit error sink observes cleanup effects during unwinding.
    Uncaught(BlockNodeId),
    /// A branch interrupted at the function's last cleanup can finish that
    /// region without reaching the function's implicit return.
    Interrupted(BlockNodeId),
}

impl Continuation {
    /// First executable block of the cleanup.
    fn body(self) -> BlockNodeId {
        match self {
            Self::Return(body)
            | Self::Throw(body)
            | Self::Uncaught(body)
            | Self::Interrupted(body) => body,
        }
    }
}

/// Allocate the cleanup region once, before wiring its internal branches.
fn unwind(
    output: &mut FileFlow,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    copies: &mut BTreeMap<Continuation, Count>,
    transfer: Continuation,
) -> Result<Count, WalkError> {
    let body = transfer.body();
    let entry = copies.entry(transfer);
    match entry {
        Entry::Occupied(slot) => Ok(*slot.get()),
        Entry::Vacant(slot) => {
            let after = regions.get(&body).ok_or(WalkError::Library)?;
            let index = output.blocks.len().into();
            output
                .blocks
                .extend_from_within(body.index()..after.index());
            Ok(*slot.insert(index))
        }
    }
}

/// Only a completed block can leave normally through a cleanup. An
/// exception crosses it before an enclosing catch, but after a local catch.
fn connect(
    cfg: &ControlFlowGraph,
    nodes: &AstNodes<'_>,
    output: &mut FileFlow,
) -> Result<Vec<Count>, WalkError> {
    let regions = cleanup_regions(nodes, cfg)?;
    let mut copies = BTreeMap::new();
    for index in cfg.graph().node_indices() {
        let mut edges: Vec<Successor> = Vec::new();
        let end = output
            .blocks
            .get(index.index())
            .ok_or(WalkError::Library)?
            .end;
        if end == FlowEnd::Open {
            for edge in cfg.graph().edges(index) {
                if matches!(
                    edge.weight(),
                    EdgeType::Normal | EdgeType::Jump | EdgeType::Backedge | EdgeType::Join
                ) {
                    edges.push((FlowEdge::Control, edge.target().index().into()));
                }
            }
        }
        let catch = handler(cfg, index);
        let mut exceptional = match catch {
            Handler::Caught(target) => Some(target.index().into()),
            Handler::Uncaught => None,
        };
        if let Ok(body) = cleanup_body(cfg, index) {
            // Oxc attaches Finalize to every protected block. An open block
            // with a control successor is still evaluating the try or catch.
            // Only its normal exit can enter the fallthrough cleanup.
            let continued = !edges.is_empty();
            if !continued && end != FlowEnd::Throw {
                let to = if end == FlowEnd::Open
                    && !cfg
                        .graph()
                        .edges(index)
                        .any(|edge| matches!(edge.weight(), EdgeType::Unreachable))
                {
                    body.index().into()
                } else {
                    unwind(output, &regions, &mut copies, Continuation::Return(body))?
                };
                edges.push((FlowEdge::Control, to));
            }
            if catch == handler(cfg, body) {
                let transfer = if matches!(catch, Handler::Caught(_)) || end == FlowEnd::Throw {
                    Continuation::Throw(body)
                } else if continued {
                    interrupted_branch(output, &regions, body)?
                } else {
                    Continuation::Uncaught(body)
                };
                exceptional = Some(unwind(output, &regions, &mut copies, transfer)?);
            }
        }
        if let Some(target) = exceptional {
            edges.push((FlowEdge::Exception, target));
        }
        output
            .blocks
            .get_mut(index.index())
            .ok_or(WalkError::Library)?
            .edges = edges;
    }
    link_copies(cfg, output, &regions, copies)
}

/// Copied cleanups keep their native syntax identity. Member lists are
/// populated only after projecting the requested paths.
fn link_copies(
    cfg: &ControlFlowGraph,
    output: &mut FileFlow,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    copies: BTreeMap<Continuation, Count>,
) -> Result<Vec<Count>, WalkError> {
    let native = cfg.graph().node_count();
    let mut origins = vec![Count(0); output.blocks.len() - native];
    for (transfer, entry) in copies {
        let body = transfer.body();
        let after = regions.get(&body).ok_or(WalkError::Library)?.index();
        for source in body.index()..after {
            let mut edges = output
                .blocks
                .get(source)
                .ok_or(WalkError::Library)?
                .edges
                .clone();
            edges.retain_mut(|(_, target)| {
                if (body.index()..after).contains(&target.0) {
                    *target = (entry.0 + target.0 - body.index()).into();
                    return true;
                }
                if target.0 == after {
                    if matches!(transfer, Continuation::Throw(_))
                        && let Handler::Caught(catch) = handler(cfg, body)
                    {
                        *target = catch.index().into();
                    } else {
                        return false;
                    }
                }
                true
            });
            let destination = entry.0 + source - body.index();
            *origins
                .get_mut(destination - native)
                .ok_or(WalkError::Library)? = source.into();
            let block = output
                .blocks
                .get_mut(destination)
                .ok_or(WalkError::Library)?;
            if !edges.iter().any(|(edge, _)| *edge == FlowEdge::Control) {
                block.end = match transfer {
                    Continuation::Uncaught(_) => FlowEnd::Throw,
                    Continuation::Throw(_) if block.end == FlowEnd::Open => FlowEnd::Throw,
                    Continuation::Return(_) if block.end == FlowEnd::Open => FlowEnd::Value,
                    Continuation::Return(_)
                    | Continuation::Throw(_)
                    | Continuation::Interrupted(_) => block.end,
                };
            }
            block.edges = edges;
        }
    }
    Ok(origins)
}

/// An implicit return with no intervening statement bounds the cleanup region.
fn interrupted_branch(
    output: &FileFlow,
    regions: &BTreeMap<BlockNodeId, BlockNodeId>,
    body: BlockNodeId,
) -> Result<Continuation, WalkError> {
    let after = regions.get(&body).ok_or(WalkError::Library)?;
    let next = output.blocks.get(after.index()).ok_or(WalkError::Library)?;
    if next.end == FlowEnd::Implicit && next.instructions.is_empty() {
        Ok(Continuation::Interrupted(body))
    } else {
        Ok(Continuation::Uncaught(body))
    }
}

/// Keep syntax identities and graph edges independent of any path query.
fn project(semantic: &Semantic<'_>, output: &mut FileFlow) -> Result<Vec<Count>, WalkError> {
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    for index in graph.node_indices() {
        let block = cfg.basic_block(index);
        let mut end = FlowEnd::Open;
        let mut instructions = Vec::new();
        for instruction in block.instructions() {
            match instruction.kind {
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
                        && let Some(id) = instruction.node_id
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
    connect(cfg, semantic.nodes(), output)
}

/// Trace only requested reachability, including non-breaking loops.
fn reachable_blocks(semantic: &Semantic<'_>, demand: GraphDemand) -> Result<Vec<Flag>, WalkError> {
    if demand != GraphDemand::Reachability {
        return Ok(Vec::new());
    }
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    let nodes = semantic.nodes();
    let mut pending = vec![nodes.cfg_id(nodes.program().node_id.get())];
    let mut reached = vec![Flag::Lowered; graph.node_count()];
    let mut always_taken = BTreeSet::new();
    for block in graph.node_indices() {
        // A pre-test loop checks its backedge target. A post-test loop
        // checks the source, independently of the body instruction count.
        for edge in graph
            .edges(block)
            .filter(|edge| matches!(edge.weight(), EdgeType::Backedge))
        {
            let header = edge.target();
            for condition in [header, block] {
                let instructions = cfg.basic_block(condition).instructions();
                let unconditional = condition == header
                    && instructions.is_empty()
                    && graph
                        .edges(header)
                        .any(|it| matches!(it.weight(), EdgeType::Jump));
                if unconditional
                    || instructions.iter().any(|it| {
                        matches!(it.kind, InstructionKind::Condition)
                            && it.node_id.is_some_and(|id| {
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
                    let _inserted = always_taken.insert(condition);
                }
            }
        }
        // Function bodies have independent entries, even after a terminating statement.
        pending.extend(
            graph
                .edges(block)
                .filter(|edge| matches!(edge.weight(), EdgeType::NewFunction))
                .map(|edge| edge.target()),
        );
    }
    while let Some(block) = pending.pop() {
        let flag = reached.get_mut(block.index()).ok_or(WalkError::Library)?;
        if *flag == Flag::Raised || cfg.basic_block(block).is_unreachable() {
            continue;
        }
        *flag = Flag::Raised;
        for edge in graph.edges(block) {
            // Exclude only the false branch. A break has its own jump to the successor.
            if matches!(edge.weight(), EdgeType::Unreachable)
                || (matches!(edge.weight(), EdgeType::Normal) && always_taken.contains(&block))
            {
                continue;
            }
            pending.push(edge.target());
        }
    }
    Ok(reached)
}
/// Resolve the requested basic block column.
pub(super) fn answer(
    semantic: &Semantic<'_>,
    node: &AstNode<'_>,
    property: Property,
    live: &[Flag],
) -> Result<SyntaxValue, FactMiss> {
    let block = semantic.nodes().cfg_id(node.id());
    if property == Property::FlowPath {
        let Ok(index) = u32::try_from(block.index()) else {
            return Err(FactMiss::Block);
        };
        return Ok(SyntaxValue::Number(i64::from(index).into()));
    }
    if property == Property::FlowReachable {
        return Ok(SyntaxValue::Number(
            i64::from(*live.get(block.index()).ok_or(FactMiss::Block)? == Flag::Raised).into(),
        ));
    }
    let instructions = semantic
        .cfg()
        .ok_or(FactMiss::Block)?
        .basic_block(block)
        .instructions();
    if property == Property::FlowImplicitReturn {
        return Ok(SyntaxValue::Number(
            i64::from(
                instructions
                    .iter()
                    .any(|it| matches!(it.kind, InstructionKind::ImplicitReturn)),
            )
            .into(),
        ));
    }
    Err(FactMiss::Block)
}
/// Resolve requests that require binding or control-flow analysis.
pub(super) trait GraphServicePort {
    /// Build the shared scope and flow graph only for surviving requests.
    fn resolve_graph(
        &self,
        diagnose: DiagnosticDemand,
        diagnostics: &mut Vec<ByteSpan>,
        output: &mut FileFlow,
        reads: &mut [FactRequest],
        demand: GraphDemand,
    ) -> Result<(), WalkError>;
}
impl<I: Instruments, V, H> GraphServicePort for NativeReader<'_, '_, I, V, H> {
    /// Build the shared scope and flow graph only for surviving requests.
    fn resolve_graph(
        &self,
        diagnose: DiagnosticDemand,
        diagnostics: &mut Vec<ByteSpan>,
        output: &mut FileFlow,
        reads: &mut [FactRequest],
        demand: GraphDemand,
    ) -> Result<(), WalkError> {
        let program = &self.parsed.program;
        let mark = self
            .instruments
            .enter(concat!(module_path!(), stringify!(.), stringify!(semantic)).into());
        let cfg = demand != GraphDemand::Bindings;
        let graph = cfg.then(|| {
            self.instruments
                .enter(concat!(module_path!(), stringify!(.), stringify!(cfg)).into())
        });
        let analysis = SemanticBuilder::new()
            .with_check_syntax_error(diagnose == DiagnosticDemand::Include)
            .with_build_nodes(true)
            .with_cfg(cfg)
            .build(program);
        diagnostics.extend(
            analysis
                .diagnostics
                .iter()
                .filter_map(|issue| issue.labels.as_slice().first())
                .map(|label| ByteSpan {
                    start: label.offset().into(),
                    end: label.offset().saturating_add(label.len()).into(),
                }),
        );
        let semantic = analysis.semantic;
        if let Some(graph) = graph {
            self.instruments.leave(graph, &[]);
        }
        self.instruments.leave(mark, &[]);
        let live = reachable_blocks(&semantic, demand)?;
        let entries = self.fill(&semantic, &live, reads);
        if !entries.is_empty() {
            let origins = project(&semantic, output)?;
            super::semantics::project_sites(&semantic, output, entries, &origins)?;
        }
        Ok(())
    }
}
