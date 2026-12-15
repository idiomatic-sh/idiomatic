//! The borrowed plan preserves node, subject and emitted rule identities independently.
use super::{
    service,
    types::{LogicalNode, PlanInputList, StepScope, SubjectScope},
};
use crate::operator_catalog::types::OperatorCall;

#[test]
fn sparse_rules_keep_their_node_and_column_ordinals() {
    let mut plan = service::logical_program();
    let operation = OperatorCall::Base(0.into());
    for _ in 0_usize..2 {
        let _node = service::node(
            &mut plan,
            LogicalNode {
                call: &operation,
                inputs: PlanInputList(&[]),
                scope: StepScope::PerFile,
            },
        );
    }
    service::emit(&mut plan, 19.into(), 1.into(), 3.into());
    service::subject(&mut plan, 1.into(), SubjectScope::AdmittedBy(3.into()));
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
