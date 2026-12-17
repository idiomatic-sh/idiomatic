//! Unit tests for control-flow catalog vocabulary words and graph clearing.
use super::interface::FlowServicePort;

use super::types::{FlowEdgeKind, FlowStepKind};
use instrumentation::Off;

#[test]
fn each_edge_kind_has_its_catalog_word() {
    check(&super::factory::new(Off));
}
fn check(service: &impl FlowServicePort) {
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
    let vocabulary = service;
    let words = kinds.map(|kind| {
        let measured = vocabulary.flow_edge_word(kind);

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
    let vocabulary = super::factory::new(Off);
    let words = kinds.map(|kind| {
        let measured = vocabulary.flow_step_word(kind);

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
