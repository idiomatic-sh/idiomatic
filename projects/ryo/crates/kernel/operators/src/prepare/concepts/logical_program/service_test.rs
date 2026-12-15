//! Captures own the original inputs independently of the transient plan.
use super::factory;
use super::interface::LogicalProgramServicePort as _;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::{
    LogicalCapacity, LogicalNode, LogicalProgram, PlanInput, PlanInputList, StepScope, SubjectScope,
};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;

#[test]
fn captured_inputs_nodes_and_rules_outlive_the_authored_graph() {
    let builder = factory::new(Off);
    let owned = {
        let source = PlanInput::Supplied(5.into());
        let call = OperatorCall::Base(0.into());
        let inputs = [source];
        let mut plan = LogicalProgram::default();
        builder.reserve_logical(
            &mut plan,
            LogicalCapacity {
                sources: Count::from(1_usize),
                nodes: Count::from(1_usize),
                emits: Count::from(1_usize),
            },
        );
        builder.input(&mut plan, source, Shape::from(Vec::new()));
        let node = builder.node(
            &mut plan,
            LogicalNode {
                call: &call,
                inputs: PlanInputList(&inputs),
                scope: StepScope::PerFile,
            },
        );
        assert_eq!(node, 0.into());
        builder.subject(&mut plan, node, SubjectScope::AdmittedBy(7.into()));
        builder.emit(&mut plan, 13.into(), node, 2.into());
        builder.capture_logical(&plan)
    };
    let lists = builder.borrow_owned_lists(&owned);
    let restored = builder.build_borrowed_logical(&owned, &lists);
    let graph = restored.as_ref();
    assert!(
        matches!(graph.sources.as_slice(),[decl] if matches!(decl.source,PlanInput::Supplied(i) if usize::from(i)==5))
    );
    assert!(
        matches!(graph.nodes.as_slice(),[node] if matches!(node.inputs.0,[PlanInput::Supplied(i)] if usize::from(*i)==5) && matches!(node.call,OperatorCall::Base(_)))
    );
    assert!(
        matches!(graph.subjects.as_slice(),[SubjectScope::AdmittedBy(column)] if u32::from(*column)==7)
    );
    assert!(
        matches!(graph.emits.as_slice(),[emit] if emit.node==0.into() && emit.rule==13.into() && emit.column==2.into())
    );
}
