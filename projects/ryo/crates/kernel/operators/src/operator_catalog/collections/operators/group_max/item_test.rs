//! Signed group order with stable ties, repeated rows and independent partitions.
use crate::cases::Recipe;
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::{
    operator_catalog::types::GroupOrderArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName,
};

#[test]
fn maximum_keeps_all_signed_ties_in_input_order() {
    let neg = (-3_i64).cast_unsigned();
    let arguments = GroupOrderArguments {
        from: 0.into(),
        keys: vec!["0".to_owned().into()],
        order: "1".to_owned().into(),
    };
    assert_eq!(
        super::factory::new(&arguments).inputs(),
        crate::operands::types::StepInputs(vec![0.into()])
    );
    let call = OperatorCall::GroupMax(arguments);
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
    assert_eq!(actual, [[1, 5, 50], [1, 5, 53], [2, 8, 71], [2, 8, 72]]);
    assert_eq!(
        crate::test_dispatch::hosted_rowset(&call, &[(3, &[])]).unwrap(),
        Vec::<Vec<u64>>::new()
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(GroupMax, super::factory::new),
        OperatorName::GroupMax,
        &[0],
        crate::test_operations::schema(),
        Recipe::Read,
    );
}

#[test]
fn compatible_arguments_cannot_substitute_another_operator() {
    let failure = std::panic::catch_unwind(|| {
        crate::cases::check_operator(
            &crate::cases::operator_calls(),
            operator_sample!(GroupMax, super::factory::new),
            OperatorName::GroupMin,
            &[0],
            crate::test_operations::schema(),
            Recipe::Read,
        );
    })
    .expect_err("GroupMax cannot witness GroupMin");
    assert!(
        failure
            .downcast_ref::<String>()
            .expect("identity mismatch")
            .contains("concrete operator identity")
    );
}
