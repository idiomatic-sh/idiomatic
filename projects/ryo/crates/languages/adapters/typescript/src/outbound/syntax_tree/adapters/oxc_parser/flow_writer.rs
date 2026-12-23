//! Materialize control flow only when demanded.
use super::{
    schemas,
    types::{GrammarMapping, ReadMiss},
};
use crate::domain::packages::constants::EMPTY;
use oxc_ast::AstKind;
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, InstructionKind, ReturnInstructionKind,
    graph::visit::EdgeRef as _,
};
use oxc_semantic::{AstNode, AstNodes, Semantic};
use oxc_span::GetSpan as _;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEdge, FlowEnd, FlowSite, SyntaxValue,
};
use ryo_language::{
    ByteSpan, Count, Flag, SyntaxProperty as Property, connection::errors::WalkError,
};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
/// Graph plus execution reachability.
pub(super) struct Cfg<'a> {
    /// Native identities for direct fact reads.
    pub(super) semantic: Semantic<'a>,
    /// Projected edges and syntax.
    pub(super) graph: FileFlow,
    /// Reachability by original block number.
    pub(super) live: Vec<Flag>,
}
/// Keep one site for every semantic node. Original IDs are preorder positions.
pub(super) fn build(semantic: Semantic<'_>) -> Result<Cfg<'_>, WalkError> {
    let mut output = FileFlow::default();
    let origins = project(&semantic, &mut output)?;
    let nodes = semantic.nodes();
    for node in nodes.iter() {
        let block = nodes.cfg_id(node.id()).index();
        let members = &mut output
            .blocks
            .get_mut(block)
            .ok_or(WalkError::Library)?
            .members;
        let index = Count(members.len());
        members.push(output.sites.len().into());
        output.sites.push(FlowSite {
            operator: if let AstKind::LogicalExpression(expr) = node.kind() {
                expr.operator.as_str()
            } else if let AstKind::BinaryExpression(expr) = node.kind() {
                expr.operator.as_str()
            } else {
                EMPTY
            },
            span: ByteSpan {
                start: node.span().start.into(),
                end: node.span().end.into(),
            },
            kind: match schemas::node_kind(node.kind()) {
                GrammarMapping::Emit(it) => it.into(),
                GrammarMapping::Transparent => EMPTY,
            },
            parent: Count(nodes.parent_id(node.id()).index()),
            block: block.into(),
            ordinal: index,
        });
    }
    let native = output.blocks.len() - origins.len();
    let (originals, copies) = output.blocks.split_at_mut(native);
    for (block, origin) in copies.iter_mut().zip(origins) {
        let source = originals.get(origin.0).ok_or(WalkError::Library)?;
        block.members.clone_from(&source.members);
    }

    let live = reachable_blocks(&semantic)?;
    Ok(Cfg {
        semantic,
        graph: output,
        live,
    })
}
/// Successor category and dense destination.
type Successor = (FlowEdge, Count);
/// Exceptional continuation after resolving handlers and cleanup.
enum ExceptionalEdge {
    /// No transfer to a local handler.
    Absent,
    /// Destination in the projected graph.
    Target(Count),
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
            bodies.extend([(
                nodes.cfg_id(stmt.block.node_id.get()),
                nodes.cfg_id(cleanup.node_id.get()),
            )]);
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
            regions.extend([(body, exit.target())]);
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
            Handler::Caught(target) => ExceptionalEdge::Target(target.index().into()),
            Handler::Uncaught => ExceptionalEdge::Absent,
        };
        if let Ok(body) = cleanup_body(cfg, index) {
            // Oxc attaches Finalize to every protected block. An open block
            // with a control successor is still evaluating the try or catch.
            // Only its normal exit can enter the fallthrough cleanup.
            let continuation = edges.len();
            if continuation == 0 && end != FlowEnd::Throw {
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
                } else if continuation > 0 {
                    interrupted_branch(output, &regions, body)?
                } else {
                    Continuation::Uncaught(body)
                };
                exceptional =
                    ExceptionalEdge::Target(unwind(output, &regions, &mut copies, transfer)?);
            }
        }
        if let ExceptionalEdge::Target(target) = exceptional {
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
                    return (entry.0..entry.0 + after - body.index()).contains(&target.0);
                }
                if target.0 == after
                    && matches!(transfer, Continuation::Throw(_))
                    && let Handler::Caught(catch) = handler(cfg, body)
                {
                    *target = catch.index().into();
                }
                target.0 != after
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
fn reachable_blocks(semantic: &Semantic<'_>) -> Result<Vec<Flag>, WalkError> {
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
                if condition == header
                    && instructions.is_empty()
                    && graph
                        .edges(header)
                        .any(|it| matches!(it.weight(), EdgeType::Jump))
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
                    always_taken.extend([condition]);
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
) -> Result<SyntaxValue, ReadMiss> {
    let block = semantic.nodes().cfg_id(node.id());
    if property == Property::FlowPath {
        let Ok(index) = u32::try_from(block.index()) else {
            return Err(ReadMiss::Block);
        };
        return Ok(SyntaxValue::Number(i64::from(index).into()));
    }
    if property == Property::FlowReachable {
        return Ok(SyntaxValue::Number(
            i64::from(*live.get(block.index()).ok_or(ReadMiss::Block)? == Flag::Raised).into(),
        ));
    }
    let instructions = semantic
        .cfg()
        .ok_or(ReadMiss::Block)?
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
    Err(ReadMiss::Block)
}
