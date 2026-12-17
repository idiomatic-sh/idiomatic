//! Unit tests for `ElementReadsService`, foreign-position safety, and embedded bisection.
use super::interface::ElementReads as _;
use super::service;
use super::service::{
    ElementReadsService, FirstTokenService, child_of_kind, size_at, syntax_acceptance,
};
use super::types::{Elements, FirstToken};
use crate::author::concepts::builders::interface::Builders as _;
use crate::author::concepts::builders::service as builders;
use crate::author::concepts::builders::service::BuildersService;
use crate::author::concepts::flow::types::{
    BlockNumber, EdgeOrdinal, FlowBlockFact, FlowEdgeFact, FlowEdgeKind, FlowGraph, FlowMemberFact,
    FlowStepFact, FlowStepKind, StepOrdinal,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use instrumentation::Off;
use ryo_relations::cells::types::Flag;
use ryo_table::table::types::{Offset, Position};
use ryo_tree::tree_read::types::{
    EmbeddedMapping, EmbeddedSource, Extent, KindBits, SyntaxAcceptance,
};

/// Native elements end at this position; embedded source `i` spans `NATIVE + 4i .. +3`.
const NATIVE: u32 = 1000;

#[test]
fn syntax_acceptance_is_separate_and_resets_conservatively() {
    let mut elements = Elements::default();
    assert_eq!(
        syntax_acceptance(&elements),
        SyntaxAcceptance::Undetermined,
        "fresh table defaults to Undetermined"
    );
    let mut symbols = Symbols::default();
    {
        let mut builder =
            BuildersService.table_builder(&mut elements, &mut symbols, ByteSlice::from(&b"x"[..]));
        builders::set_syntax_acceptance(&mut builder, SyntaxAcceptance::Rejected);
    }
    assert_eq!(
        syntax_acceptance(&elements),
        SyntaxAcceptance::Rejected,
        "explicit acceptance verdict is retained"
    );
    service::clear_elements(&mut elements);
    assert_eq!(
        syntax_acceptance(&elements),
        SyntaxAcceptance::Undetermined,
        "clearing resets acceptance to Undetermined"
    );
}

#[test]
fn a_node_with_a_token_is_two_positions_with_its_root() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let source = ByteSlice::from(&b"fn"[..]);
    let mut builder = BuildersService.table_builder(&mut elements, &mut symbols, source);
    BuildersService.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
    BuildersService.token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    BuildersService.leave_node(&mut builder, Offset::from(2_u32));
    assert_eq!(
        ElementReadsService.end_of(&elements),
        Position::from(2_u32),
        "table has two positions"
    );
    assert_eq!(
        ElementReadsService.positions(&elements).count(),
        2_usize,
        "positions iterates two elements"
    );
    assert_eq!(
        ElementReadsService
            .children(&elements, Position::from(0_u32))
            .count(),
        1_usize,
        "root has one direct child"
    );
    assert_eq!(
        ElementReadsService.start_at(&elements, Position::from(1_u32)),
        Offset::from(0_u32),
        "token start offset matches"
    );
    assert_eq!(
        ElementReadsService.end_at(&elements, Position::from(1_u32)),
        Offset::from(2_u32),
        "token end offset matches"
    );
    assert_eq!(
        ElementReadsService.kind_at(&elements, Position::from(1_u32)),
        KindBits::from(2_u16),
        "token kind matches"
    );
}

#[test]
fn a_child_is_found_by_its_kind_and_a_node_holds_the_text_of_its_first_token() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let mut builder =
        BuildersService.table_builder(&mut elements, &mut symbols, ByteSlice::from(&b"fn"[..]));
    BuildersService.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
    BuildersService.token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    BuildersService.leave_node(&mut builder, Offset::from(2_u32));
    assert_eq!(
        child_of_kind(&elements, Position::from(0_u32), KindBits::from(2_u16)),
        Some(Position::from(1_u32)),
        "matching child kind is located"
    );
    assert_eq!(
        child_of_kind(&elements, Position::from(0_u32), KindBits::from(9_u16)),
        None,
        "absent child kind returns none"
    );
    let tokens = FirstTokenService::new(&Off);
    assert_eq!(
        tokens.first_token_text(&elements, Position::from(0_u32)),
        FirstToken::Text(ElementReadsService.text_at(&elements, Position::from(1_u32))),
        "first direct token child supplies text"
    );
    assert_eq!(
        tokens.first_token_text(&elements, Position::from(1_u32)),
        FirstToken::NoToken,
        "leaf token has no child token"
    );
}

#[test]
fn a_foreign_position_read_returns_default_and_write_is_ignored() {
    let mut elements = Elements::default();
    service::set_number(
        &mut elements.inner_mut().size,
        Position::from(3_u32),
        Extent::from(1_u32),
    );
    assert_eq!(
        size_at(&elements, Position::from(3_u32)),
        Extent::default(),
        "foreign position write leaves empty table untouched"
    );
    assert_eq!(
        ElementReadsService.kind_at(&elements, Position::from(3_u32)),
        KindBits::default(),
        "foreign position kind returns default"
    );
}

#[test]
fn an_embedded_source_is_found_in_logarithmic_comparisons() {
    let rows = 1024_u32;
    let spans = 1024_u32;
    let mut elements = Elements::default();
    elements.inner_mut().engine.embedded = (0_u32..spans)
        .map(|index| EmbeddedSource {
            host: Position::from(index),
            root: Position::from(NATIVE + 4_u32 * index),
            end: Position::from(NATIVE + 4_u32 * index + 3_u32),
            mapping: EmbeddedMapping::WholeHost,
        })
        .collect();
    let mut comparisons = 0_u64;
    let last = u64::from(NATIVE + 4_u32 * spans);
    for row in 0_u64..u64::from(rows) {
        let raw = u32::try_from(row * last / u64::from(rows)).unwrap_or(u32::MAX);
        let at = Position::from(raw);
        let expected = raw
            .checked_sub(NATIVE)
            .filter(|offset| offset % 4_u32 < 3_u32)
            .map(|offset| Position::from(offset / 4_u32));
        let counted = service::holding(&elements.inner().engine.embedded, at, |source| {
            comparisons += 1_u64;
            source.root..source.end
        });
        let found = service::embedded_source_at(&elements, at);
        assert_eq!(found, counted, "bisection matches counted search");
        assert_eq!(
            found.map(|source| source.host),
            expected,
            "carrier host matches expected span"
        );
    }
    let depth = u64::from((spans + 1_u32).next_power_of_two().trailing_zeros());
    assert!(
        comparisons <= u64::from(rows) * (depth + 2_u64),
        "embedded source lookups stay logarithmic"
    );
}

#[test]
fn a_cleared_graph_writes_no_row() {
    let mut graph = FlowGraph {
        blocks: vec![FlowBlockFact {
            reachable: Flag::Raised,
            live: Flag::Raised,
            implicit_return: Flag::Lowered,
        }],
        edges: vec![FlowEdgeFact {
            source: BlockNumber::from(0_u32),
            target: BlockNumber::from(0_u32),
            kind: FlowEdgeKind::Backedge,
            ordinal: EdgeOrdinal::from(0_u32),
        }],
        steps: vec![FlowStepFact {
            block: BlockNumber::from(0_u32),
            ordinal: StepOrdinal::from(0_u32),
            kind: FlowStepKind::Statement,
            node: Position::from(1_u32),
        }],
        members: vec![FlowMemberFact {
            node: Position::from(1_u32),
            block: BlockNumber::from(0_u32),
        }],
    };
    super::service::clear_flow(&mut graph);
    assert_eq!(
        graph.blocks.len() + graph.edges.len() + graph.steps.len() + graph.members.len(),
        0_usize,
        "clearing empties every flow vector"
    );
}
