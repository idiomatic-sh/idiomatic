//! Captures own the original inputs independently of the transient plan.
use super::interface::LogicalProgramServicePort;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::{
    BorrowedPlanLists, DeclaredInput, LogicalCapacity, LogicalNode, LogicalProgram,
    OwnedDeclaredSource, OwnedLogicalGraph, OwnedLogicalProgram, OwnedPlanInput, PlanInput,
    PlanInputList, RuleOutput, StepScope, SubjectScope,
};
use crate::steps::types::PlanNodeId;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;

#[test]
fn graph_mutations_and_reconstruction_match_the_declared_records() {
    check(&super::factory::new(Off));
}

/// Compare graph mutations with records assembled independently of the service.
fn check(service: &impl LogicalProgramServicePort) {
    let call = OperatorCall::Base(0.into());
    let inputs = [PlanInput::Supplied(5.into())];
    let mut graph = LogicalProgram::default();
    let expected = with_input();
    let source = PlanInput::Supplied(5.into());
    assert_ne!(graph, expected);
    service.input(&mut graph, source, Shape::from(Vec::new()));
    assert_eq!(graph, expected);

    let first = PlanNodeId::from(0);
    let second = PlanNodeId::from(1);
    let node = LogicalNode {
        call: &call,
        inputs: PlanInputList(&inputs),
        scope: StepScope::PerFile,
    };
    assert_eq!(service.node(&mut graph, node), first);
    let with_node = with_subject(&call, &inputs, SubjectScope::AllRows);
    assert_eq!(graph, with_node);
    let later = LogicalNode {
        call: &call,
        inputs: PlanInputList(&[]),
        scope: StepScope::CrossFile,
    };
    let mut longer = with_subject(&call, &inputs, SubjectScope::AllRows);
    assert_eq!(service.node(&mut longer, later), second);

    let admitted = with_subject(&call, &inputs, SubjectScope::AdmittedBy(7.into()));
    assert_ne!(graph, admitted);
    service.subject(&mut graph, first, SubjectScope::AdmittedBy(7.into()));
    assert_eq!(graph, admitted);

    let emitted = with_output(&call, &inputs);
    assert_ne!(graph, emitted);
    service.emit(&mut graph, 13.into(), first, 2.into());
    assert_eq!(graph, emitted);

    let empty = LogicalProgram::default();
    let blank = empty_capture();
    let filled = single_capture();
    assert_eq!(service.capture_logical(&empty), blank);
    assert_eq!(service.capture_logical(&graph), filled);
    let no_inputs = BorrowedPlanLists(vec![]);
    let one_input = BorrowedPlanLists(vec![vec![PlanInput::Supplied(5.into())]]);
    assert_eq!(service.borrow_owned_lists(&blank), no_inputs);
    assert_eq!(service.borrow_owned_lists(&filled), one_input);
    assert_eq!(service.build_borrowed_logical(&blank, &no_inputs), empty);
    assert_eq!(service.build_borrowed_logical(&filled, &one_input), emitted);
}

#[test]
fn capture_observes_the_transfer_and_releases_the_original_call() {
    let recorder = Recorder::default();
    let builder = super::factory::new(recorder.clone());
    let owned = {
        let call = OperatorCall::Base(0.into());
        let mut plan = LogicalProgram::default();
        let node = builder.node(
            &mut plan,
            LogicalNode {
                call: &call,
                inputs: PlanInputList(&[]),
                scope: StepScope::PerFile,
            },
        );
        builder.emit(&mut plan, 13.into(), node, 2.into());
        builder.capture_logical(&plan)
    };
    let lists = builder.borrow_owned_lists(&owned);
    let restored = builder.build_borrowed_logical(&owned, &lists);
    assert_eq!(
        restored.as_ref().emits,
        [RuleOutput {
            rule: 13.into(),
            node: 0.into(),
            column: 2.into()
        }]
    );
    let snapshot = recorder.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for point in [
        "ryo_operators::prepare::concepts::logical_program::service::capture_logical",
        "ryo_operators::prepare::concepts::logical_program::service::borrow_owned_lists",
        "ryo_operators::prepare::concepts::logical_program::service::build_borrowed_logical",
    ] {
        assert_eq!(points[point].calls, 1);
    }
}

/// An empty capture has no per-node lists or emit records.
fn empty_capture() -> OwnedLogicalProgram {
    OwnedLogicalProgram(OwnedLogicalGraph {
        calls: vec![],
        node_inputs: vec![],
        scopes: vec![],
        sources: vec![],
        emits: vec![],
        subjects: vec![],
    })
}

/// A captured call owns its supplied input, output column and subject restriction.
fn single_capture() -> OwnedLogicalProgram {
    OwnedLogicalProgram(OwnedLogicalGraph {
        calls: vec![OperatorCall::Base(0.into())],
        node_inputs: vec![Box::new([OwnedPlanInput::Supplied(5.into())])],
        scopes: vec![StepScope::PerFile],
        sources: vec![OwnedDeclaredSource {
            input: OwnedPlanInput::Supplied(5.into()),
            shape: Shape::from(Vec::new()),
        }],
        emits: vec![RuleOutput {
            rule: 13.into(),
            node: 0.into(),
            column: 2.into(),
        }],
        subjects: vec![SubjectScope::AdmittedBy(7.into())],
    })
}

/// A single declared input before any operator has been added.
fn with_input<'a>() -> LogicalProgram<'a> {
    let mut graph = LogicalProgram::default();
    graph.as_mut().sources.push(DeclaredInput {
        source: PlanInput::Supplied(5.into()),
        shape: Shape::from(Vec::new()),
    });
    graph
}

/// The single-node graph with its expected admission policy.
fn with_subject<'a>(
    call: &'a OperatorCall,
    inputs: &'a [PlanInput<'a>],
    scope: SubjectScope,
) -> LogicalProgram<'a> {
    let mut graph = with_input();
    graph.as_mut().nodes.push(LogicalNode {
        call,
        inputs: PlanInputList(inputs),
        scope: StepScope::PerFile,
    });
    graph.as_mut().subjects.push(scope);
    graph
}

/// The single-node graph after rule thirteen has selected its output.
fn with_output<'a>(call: &'a OperatorCall, inputs: &'a [PlanInput<'a>]) -> LogicalProgram<'a> {
    let mut graph = with_subject(call, inputs, SubjectScope::AdmittedBy(7.into()));
    graph.as_mut().emits.push(RuleOutput {
        rule: 13.into(),
        node: 0.into(),
        column: 2.into(),
    });
    graph
}

#[test]
fn reservation_preallocates_each_column_without_registering_rows() {
    let service = super::factory::new(Off);
    let mut graph = LogicalProgram::default();
    let expected = LogicalProgram::default();
    let capacity = LogicalCapacity {
        sources: Count::from(2_usize),
        nodes: Count::from(4_usize),
        emits: Count::from(3_usize),
    };
    assert_eq!(graph.as_ref().nodes.capacity(), 0);
    service.reserve_logical(&mut graph, capacity);
    assert!(graph.as_ref().nodes.capacity() >= 4);
    assert!(graph.as_ref().subjects.capacity() >= 4);
    assert!(graph.as_ref().emits.capacity() >= 3);
    assert!(graph.as_ref().sources.capacity() >= 2);
    assert_eq!(graph, expected);
}
