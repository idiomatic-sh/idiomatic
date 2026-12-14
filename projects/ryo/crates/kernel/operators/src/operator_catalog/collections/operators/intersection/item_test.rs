//! Complete-row membership with repeated keys and encounter-order output.
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
#[test]
fn intersection_case_table() -> Result<(), crate::OperatorFault> {
    let arguments = crate::SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: crate::StepInputs(vec![0.into(), 1.into()]),
    };
    assert_eq!(
        super::factory::new(&arguments).inputs(),
        crate::StepInputs(vec![0.into(), 1.into()])
    );
    let call = crate::OperatorCall::Intersection(arguments);
    let input: &[&[u64]] = &[&[2, 0], &[1, 0], &[1, 0], &[1, 3], &[2, 3], &[2, 0]];
    let members: &[&[u64]] = &[&[2, 3], &[1, 0], &[1, 0]];
    assert_eq!(
        crate::test_dispatch::hosted_rowset(&call, &[(2, input), (2, members)])?,
        vec![vec![1, 0], vec![2, 3]]
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Intersection, super::factory::new),
        crate::OperatorName::Intersection,
        &[0, 1],
        crate::test_operations::schema(),
        crate::cases::Recipe::Columns(&[9, 8, 7, 6, 5, 4, 3, 2, 1, 0]),
    );
}
