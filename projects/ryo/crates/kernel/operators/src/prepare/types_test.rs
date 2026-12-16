//! The borrowed plan preserves node, subject and emitted rule identities independently.
use super::types::{
    BoundGraph, LogicalNode, PlanInputList, PreparedProgram, PreparingGraph, StepScope,
    SubjectScope,
};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::types::LogicalProgram;
use instrumentation::Off;

#[test]
fn sparse_rules_keep_their_node_and_column_ordinals() {
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut plan = LogicalProgram::default();
    let operation = OperatorCall::Base(0.into());
    for _ in 0_usize..2 {
        let _node = builder.node(
            &mut plan,
            LogicalNode {
                call: &operation,
                inputs: PlanInputList(&[]),
                scope: StepScope::PerFile,
            },
        );
    }
    builder.emit(&mut plan, 19.into(), 1.into(), 3.into());
    builder.subject(&mut plan, 1.into(), SubjectScope::AdmittedBy(3.into()));
    assert!(
        matches!(plan.as_ref().subjects.as_slice(), [SubjectScope::AllRows,SubjectScope::AdmittedBy(value)] if u32::from(*value)==3)
    );
    assert_eq!(
        plan.as_ref().emits,
        [super::types::RuleOutput {
            rule: 19.into(),
            node: 1.into(),
            column: 3.into()
        }]
    );
}

/// Permit tests to corrupt a bound graph without offering production workers edit access.
pub(crate) fn edit_graph(plan: &mut PreparedProgram) -> &mut BoundGraph {
    PreparingGraph::from(plan).0
}
