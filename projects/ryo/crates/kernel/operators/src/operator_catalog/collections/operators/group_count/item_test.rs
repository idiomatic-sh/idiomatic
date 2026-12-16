//! Preserve the portable aggregate field order, saturation and first missing key.
use crate::cases::Recipe;
use crate::run::concepts::row_groups::schema::AggregateCount;
use crate::test_dispatch::numeric_shape;
use crate::{
    operands::types::CountedRows, operator_catalog::errors::NoColumnNamedFault,
    operator_catalog::errors::OperatorFault, operator_catalog::types::GroupCountArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName, test_dispatch,
};
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/aggregate/service_test.rs";
fn counted(keys: &[&str]) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let call = OperatorCall::GroupCount(GroupCountArguments {
        from: 0.into(),
        keys: keys.iter().map(|key| (*key).to_owned().into()).collect(),
        count: "count".to_owned().into(),
        distinct: CountedRows::Every,
    });
    test_dispatch::hosted_rowset(&call, &[(2, &[&[7, 9], &[7, 9], &[7, 9], &[7, 9]])])
}
#[test]
fn domain_aggregate_service_test_succeeds() {
    crate::cases::check(
        SOURCE,
        "count_retains_repeated_key_order",
        &vec![vec![9, 7, 9, 4]],
        &counted(&["1", "0", "1"]).unwrap(),
    );
    super::super::group_digest::item_test::check_digest_order(SOURCE);
    let expected = usize::try_from(i64::MAX).unwrap_or(usize::MAX);
    crate::cases::check(
        SOURCE,
        "count_saturates_at_signed_maximum",
        &u64::try_from(expected).unwrap(),
        &u64::from(CellWord::from(AggregateCount(usize::MAX.into()))),
    );
}
#[test]
fn refuses() {
    let Err(OperatorFault::NoColumnNamed(detail)) = counted(&["4", "3"]) else {
        panic!("missing aggregate key must name its first unresolved column")
    };
    let NoColumnNamedFault { name, shape } = *detail;
    assert_eq!(shape, numeric_shape(2));
    crate::cases::check(
        SOURCE,
        "first_missing_key_is_reported",
        &"4",
        &name.as_ref(),
    );
}

#[test]
fn physical_group() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/group/item_test.rs";

    crate::cases::check(
        source,
        "a_group_runs_it",
        &true,
        &test_dispatch::group_entered("operators.kernel.group-count")?,
    );
    crate::cases::check(
        source,
        "a_union_does_not_run_it",
        &false,
        &test_dispatch::union_entered("operators.kernel.group-count")?,
    );
    Ok(())
}

#[test]
fn physical_hash_index() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/hash_index/item_test.rs";

    crate::cases::check(
        source,
        "a_group_runs_it",
        &true,
        &test_dispatch::group_entered("operators.kernel.group-count")?,
    );
    crate::cases::check(
        source,
        "a_projection_does_not_run_it",
        &false,
        &test_dispatch::project_entered("operators.kernel.group-count")?,
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(GroupCount, super::factory::new),
        OperatorName::GroupCount,
        &[0],
        crate::cases::projected(&[("key", CellKind::Number), ("count", CellKind::Number)]),
        Recipe::Read,
    );
}
