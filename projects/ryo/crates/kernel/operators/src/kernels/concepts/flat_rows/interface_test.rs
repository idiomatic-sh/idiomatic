//! An exclusive evaluation loan preserves the chosen worker's state and error.
use super::interface::FlatRowsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::RowNumber;

#[test]
fn one_worker_observes_rows_and_rejections_in_order() {
    let mut calls = Vec::new();
    let mut worker = |rows: &[RowNumber]| {
        calls.push(rows.to_vec());
        rows.first().copied().ok_or(OperatorFault::MissingInput)
    };
    check(&mut worker);
    assert_eq!(calls, [vec![7.into(), 4.into()], vec![], vec![2.into()]]);
}

fn check(worker: &mut impl FlatRowsServicePort<Output = RowNumber>) {
    assert_eq!(worker.evaluate(&[7.into(), 4.into()]), Ok(7.into()));
    assert_eq!(worker.evaluate(&[]), Err(OperatorFault::MissingInput));
    assert_eq!(worker.evaluate(&[2.into()]), Ok(2.into()));
}
