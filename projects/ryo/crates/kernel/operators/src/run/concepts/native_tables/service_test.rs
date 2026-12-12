//! Verify native tree relation materialization for base tree scans.
use super::schema::Projection;
use super::service::validate_projection;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn materializes_base_relation_tables() {
    let shape = ryo_table::Shape::from(Vec::new());
    let projection = Projection {
        writer: crate::run::types::WriterSlot::Output(0.into()),
        shape: &shape,
        form: crate::prepare::types::TreeForm::Elements,
        columns: &[],
    };
    assert_eq!(
        usize::from(validate_projection(projection).expect("valid empty projection")),
        0
    );
    let mut work = workload(OperatorName::Base, 3, Off).expect("base workload");
    let output = execute(&mut work).expect("base executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}
