//! Unit tests for `flow_table` recording, numbering, and per-file clearing.
use super::fixtures;
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::types_test::author_fixture;
use crate::walk::concepts::syntax_stream::schema::FlowEdge;
use instrumentation::Off;

use crate::author::concepts::element_reads::types::{Elements, TableBuilder};
use crate::author::concepts::flow::types::{
    BlockNumber, EdgeOrdinal, FlowBlockFact, FlowEdgeFact, FlowMemberFact, FlowStepFact,
    FlowStepKind, StepOrdinal,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_relations::cells::types::Flag;
use ryo_table::table::types::Position;

/// Builds a `FlowBlockFact` from its three flags.
const fn block(reachable: Flag, live: Flag, implicit_return: Flag) -> FlowBlockFact {
    FlowBlockFact {
        reachable,
        live,
        implicit_return,
    }
}

/// Writes three blocks, two edges, two steps, and two members into `builder`.
fn write_sample_graph(builder: &mut TableBuilder<'_>) -> [BlockNumber; 3] {
    let numbers = [
        fixtures::add_flow_block(builder, block(Flag::Raised, Flag::Raised, Flag::Lowered)),
        fixtures::add_flow_block(builder, block(Flag::Lowered, Flag::Lowered, Flag::Lowered)),
        fixtures::add_flow_block(builder, block(Flag::Raised, Flag::Lowered, Flag::Raised)),
    ];
    let edges = [
        FlowEdgeFact {
            source: BlockNumber::from(0_u32),
            target: BlockNumber::from(2_u32),
            kind: FlowEdge::Control,
            ordinal: EdgeOrdinal::from(0_u32),
        },
        FlowEdgeFact {
            source: BlockNumber::from(2_u32),
            target: BlockNumber::from(1_u32),
            kind: FlowEdge::Exception,
            ordinal: EdgeOrdinal::from(1_u32),
        },
    ];
    let steps = [
        FlowStepFact {
            block: BlockNumber::from(1_u32),
            ordinal: StepOrdinal::from(1_u32),
            kind: FlowStepKind::Statement,
            node: Position::from(0_u32),
        },
        FlowStepFact {
            block: BlockNumber::from(2_u32),
            ordinal: StepOrdinal::from(0_u32),
            kind: FlowStepKind::ReturnUndefined,
            node: Position::from(3_u32),
        },
    ];
    let members = [
        FlowMemberFact {
            node: Position::from(3_u32),
            block: BlockNumber::from(2_u32),
        },
        FlowMemberFact {
            node: Position::from(0_u32),
            block: BlockNumber::from(1_u32),
        },
    ];
    for edge in edges {
        fixtures::add_flow_edge(builder, edge);
    }
    for step in steps {
        fixtures::add_flow_step(builder, step);
    }
    for member in members {
        fixtures::add_flow_member(builder, member);
    }
    numbers
}

#[test]
fn blocks_are_numbered_from_zero_in_the_order_given() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"x"[..]),
    );
    let numbers = write_sample_graph(&mut builder);
    let graph = fixtures::flow_of(&elements);
    assert_eq!(
        numbers,
        [
            BlockNumber::from(0_u32),
            BlockNumber::from(1_u32),
            BlockNumber::from(2_u32),
        ],
        "blocks are numbered sequentially from zero"
    );
    assert_eq!(graph.blocks.len(), 3_usize, "three blocks stored");
    assert_eq!(graph.edges.len(), 2_usize, "two edges stored");
    assert_eq!(graph.steps.len(), 2_usize, "two steps stored");
    assert_eq!(graph.members.len(), 2_usize, "two members stored");
    assert_eq!(
        graph.edges.get(1_usize).map(|edge| edge.kind),
        Some(FlowEdge::Exception),
        "edge ordering and kinds are preserved"
    );
    assert_eq!(
        graph.steps.get(1_usize).map(|step| step.kind),
        Some(FlowStepKind::ReturnUndefined),
        "step ordering and kinds are preserved"
    );
}

#[test]
fn the_next_file_sees_none_of_the_last_files_graph() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    {
        let mut builder = author_fixture::writer(Off).table_builder(
            crate::author::concepts::element_reads::types::TableStorage {
                elements: &mut elements,
                symbols: &mut symbols,
            },
            ByteSlice::from(&b"x"[..]),
        );
        let _first: [BlockNumber; 3] = write_sample_graph(&mut builder);
    }
    let mut next_builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"y"[..]),
    );
    let number = fixtures::add_flow_block(
        &mut next_builder,
        block(Flag::Lowered, Flag::Raised, Flag::Lowered),
    );
    let graph = fixtures::flow_of(&elements);
    assert_eq!(
        number,
        BlockNumber::from(0_u32),
        "next file restarts block numbering at zero"
    );
    assert_eq!(
        graph.blocks,
        vec![block(Flag::Lowered, Flag::Raised, Flag::Lowered)],
        "only the new file's block is present"
    );
    assert!(graph.edges.is_empty(), "prior edges were cleared");
    assert!(graph.steps.is_empty(), "prior steps were cleared");
    assert!(graph.members.is_empty(), "prior members were cleared");
}
