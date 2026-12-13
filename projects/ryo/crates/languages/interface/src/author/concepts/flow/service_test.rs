//! Unit tests for control-flow catalog vocabulary words and graph clearing.

use super::interface::Flow as _;
use super::service::{FlowService, clear_flow};
use super::types::{
    BlockNumber, EdgeOrdinal, FlowBlockFact, FlowEdgeFact, FlowEdgeKind, FlowGraph, FlowMemberFact,
    FlowStepFact, FlowStepKind, StepOrdinal,
};
use ryo_relations::Flag;
use ryo_table::Position;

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
    clear_flow(&mut graph);
    assert_eq!(
        graph.blocks.len() + graph.edges.len() + graph.steps.len() + graph.members.len(),
        0_usize,
        "clearing empties every flow vector"
    );
}

#[test]
fn each_edge_kind_has_its_catalog_word() {
    let kinds = [
        FlowEdgeKind::Normal,
        FlowEdgeKind::Jump,
        FlowEdgeKind::Backedge,
        FlowEdgeKind::Join,
        FlowEdgeKind::Finalize,
        FlowEdgeKind::NewFunction,
        FlowEdgeKind::Unreachable,
        FlowEdgeKind::ErrorExplicit,
        FlowEdgeKind::ErrorImplicit,
    ];
    let vocabulary = super::service::FlowWordsService::new(FlowService, instrumentation::Off);
    let words = kinds.map(|kind| {
        let measured = vocabulary.flow_edge_word(kind);
        assert_eq!(measured, FlowService.flow_edge_word(kind));
        <&str>::from(measured)
    });
    assert_eq!(
        words,
        [
            "normal",
            "jump",
            "backedge",
            "join",
            "finalize",
            "new-function",
            "unreachable",
            "error-explicit",
            "error-implicit",
        ],
        "edge kinds should match catalog spellings"
    );
}

#[test]
fn each_step_kind_has_its_catalog_word() {
    let kinds = [
        FlowStepKind::Statement,
        FlowStepKind::Return,
        FlowStepKind::ReturnUndefined,
        FlowStepKind::Break,
        FlowStepKind::BreakLabeled,
        FlowStepKind::Continue,
        FlowStepKind::ContinueLabeled,
        FlowStepKind::Throw,
        FlowStepKind::Condition,
        FlowStepKind::IterationOf,
        FlowStepKind::IterationIn,
    ];
    let vocabulary = super::service::FlowWordsService::new(FlowService, instrumentation::Off);
    let words = kinds.map(|kind| {
        let measured = vocabulary.flow_step_word(kind);
        assert_eq!(measured, FlowService.flow_step_word(kind));
        <&str>::from(measured)
    });
    assert_eq!(
        words,
        [
            "statement",
            "return",
            "return-undefined",
            "break",
            "break-labeled",
            "continue",
            "continue-labeled",
            "throw",
            "condition",
            "iteration-of",
            "iteration-in",
        ],
        "step kinds should match catalog spellings"
    );
}

/// Uses different words for edges and steps to catch crossed dispatch.
struct SelectedWords;

impl super::interface::Flow for SelectedWords {
    fn flow_edge_word(&self, _: FlowEdgeKind) -> ryo_table::NameText<'static> {
        ryo_table::NameText::from("selected-edge")
    }

    fn flow_step_word(&self, _: FlowStepKind) -> ryo_table::NameText<'static> {
        ryo_table::NameText::from("selected-step")
    }
}

#[test]
fn both_catalog_words_come_from_the_selected_vocabulary() {
    let words = super::service::FlowWordsService::new(SelectedWords, instrumentation::Off);
    assert_eq!(
        words.flow_edge_word(FlowEdgeKind::Normal),
        ryo_table::NameText::from("selected-edge")
    );
    assert_eq!(
        words.flow_step_word(FlowStepKind::Statement),
        ryo_table::NameText::from("selected-step")
    );
}
