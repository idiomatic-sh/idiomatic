//! Unit tests for control-flow catalog vocabulary words and graph clearing.
use super::interface::FlowServicePort;
use crate::walk::concepts::syntax_stream::schema::FlowEdge;

use super::types::FlowStepKind;
use instrumentation::Off;

#[test]
fn each_edge_kind_has_its_catalog_word() {
    check(&super::factory::new(Off));
}
fn check(service: &impl FlowServicePort) {
    let kinds = [FlowEdge::Control, FlowEdge::Exception];
    let vocabulary = service;
    let words = kinds.map(|kind| {
        let measured = vocabulary.flow_edge_word(kind);

        <&str>::from(measured)
    });
    assert_eq!(
        words,
        ["control", "exception"],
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
