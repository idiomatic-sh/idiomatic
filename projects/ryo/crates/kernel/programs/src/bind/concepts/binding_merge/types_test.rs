//! Borrowed graph metadata for a failed preparation.
use super::types::{GraphReuse, MergedBuild};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::{PreparedProgram, RuleOrdinal};
use ryo_plan::lower::types::StepNodes;
use std::collections::BTreeMap;
use std::sync::Arc;

#[test]
fn failed_preparation_retains_its_graph_and_dense_order() {
    let ord = RuleOrdinal::from(5_u32);
    let build = MergedBuild {
        prepared: Err(OperatorFault::MissingInput),
        nodes: StepNodes::from(BTreeMap::new()),
        reuse: GraphReuse::Loaded(vec![ord]),
    };
    let answer: &Result<Arc<PreparedProgram>, OperatorFault> = build.as_ref();
    assert!(matches!(answer, Err(OperatorFault::MissingInput)));
    let nodes: &StepNodes = build.as_ref();
    assert!(nodes.as_ref().is_empty());
    let dense: &[RuleOrdinal] = build.as_ref();
    assert_eq!(dense, &[ord]);
}
