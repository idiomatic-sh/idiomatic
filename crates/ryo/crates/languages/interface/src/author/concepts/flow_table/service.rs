//! Private helpers writing and reading control-flow graphs through `TableBuilder` and `Elements`.

use crate::author::concepts::element_reads::types::{Elements, TableBuilder, TableWriting};
use crate::author::concepts::flow::types::{
    BlockNumber, FlowBlockFact, FlowEdgeFact, FlowGraph, FlowMemberFact, FlowStepFact,
};

/// Executes `keep` against the table's `FlowGraph` unless `builder` discards writes.
fn kept_flow(builder: &mut TableBuilder<'_>, keep: impl FnOnce(&mut FlowGraph)) {
    let engine = builder.engine_mut();
    if engine.writing == TableWriting::Writes {
        keep(&mut engine.elements.inner_mut().engine.flow);
    }
}

/// Appends a basic block to the file's flow graph and returns its zero-based `BlockNumber`.
pub(crate) fn add_flow_block(builder: &mut TableBuilder<'_>, block: FlowBlockFact) -> BlockNumber {
    let mut number = BlockNumber::from(0_u32);
    kept_flow(builder, |graph| {
        number = BlockNumber::from(u32::try_from(graph.blocks.len()).unwrap_or(u32::MAX));
        graph.blocks.push(block);
    });
    number
}

/// Appends one directed edge between basic blocks.
pub(crate) fn add_flow_edge(builder: &mut TableBuilder<'_>, edge: FlowEdgeFact) {
    kept_flow(builder, |graph| graph.edges.push(edge));
}

/// Appends one control-flow step belonging to a basic block.
pub(crate) fn add_flow_step(builder: &mut TableBuilder<'_>, step: FlowStepFact) {
    kept_flow(builder, |graph| graph.steps.push(step));
}

/// Appends one element-to-block membership fact.
pub(crate) fn add_flow_member(builder: &mut TableBuilder<'_>, member: FlowMemberFact) {
    kept_flow(builder, |graph| graph.members.push(member));
}

/// Borrows the control-flow graph recorded on `elements`.
#[must_use = "discarding the flow graph drops the borrowed control-flow view"]
pub(crate) const fn flow_of(elements: &Elements) -> &FlowGraph {
    &elements.inner().engine.flow
}
