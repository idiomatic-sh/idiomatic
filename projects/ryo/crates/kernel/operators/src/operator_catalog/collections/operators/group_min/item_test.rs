//! Signed group order with stable ties, repeated rows and independent partitions.
use super::super::interface::OperatorsItem as _;
use crate::cases::Recipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::{
    operator_catalog::types::GroupOrderArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName,
};

#[test]
fn minimum_keeps_all_signed_ties_in_input_order() {
    let neg = (-3_i64).cast_unsigned();
    let arguments = GroupOrderArguments {
        from: 0.into(),
        keys: vec!["0".to_owned().into()],
        order: "1".to_owned().into(),
    };
    assert_eq!(
        super::factory::new(&arguments).shape(&[]),
        Err(OperatorFault::MissingInput)
    );
    let call = OperatorCall::GroupMin(arguments);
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
        [[1, neg, 51], [2, 3, 70], [1, neg, 52], [1, neg, 51]]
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
        crate::cases::sample!(GroupMin, super::factory::new),
        OperatorName::GroupMin,
        &[0],
        crate::test_operations::schema(),
        Recipe::Read,
    );
}
