//! Signed group order with stable ties, repeated rows and independent partitions.
use super::super::interface::OperatorsItem as _;
use crate::cases::Recipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::{
    operator_catalog::types::GroupOrdinalArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName,
};
use ryo_table::table::types::CellKind;

#[test]
fn ordinal_counts_strictly_lower_distinct_rows() {
    let neg = (-3_i64).cast_unsigned();
    let arguments = GroupOrdinalArguments {
        from: 0.into(),
        keys: vec!["0".to_owned().into()],
        order: "1".to_owned().into(),
        output: "ordinal".to_owned().into(),
    };
    assert_eq!(
        super::factory::new(&arguments).shape(&[]),
        Err(OperatorFault::MissingInput)
    );
    let call = OperatorCall::GroupOrdinal(arguments);
    let rows: &[&[u64]] = &[
        &[1, 5, 50],
        &[1, neg, 51],
        &[2, 3, 70],
        &[1, neg, 52],
        &[1, neg, 51],
        &[1, 5, 53],
        &[2, 8, 71],
        &[2, 8, 72],
    ];
    let actual = crate::test_dispatch::hosted_rowset(&call, &[(3, rows)]).unwrap();
    assert_eq!(
        actual,
        [
            [1, 5, 50, 2],
            [1, neg, 51, 0],
            [2, 3, 70, 0],
            [1, neg, 52, 0],
            [1, 5, 53, 2],
            [2, 8, 71, 1],
            [2, 8, 72, 1]
        ]
    );
    assert_eq!(
        crate::test_dispatch::hosted_rowset(&call, &[(3, &[])]).unwrap(),
        Vec::<Vec<u64>>::new()
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(GroupOrdinal, super::factory::new),
        OperatorName::GroupOrdinal,
        &[0],
        crate::cases::appended(&[("output", CellKind::Number)]),
        Recipe::Read,
    );
}
