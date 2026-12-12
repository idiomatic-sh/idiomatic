//! Preserve the portable aggregate field order, saturation and first missing key.
use crate::{
    CountedRows, GroupCountArguments, OperatorCall, OperatorFault,
    test_dispatch::{hosted_rowset, numeric_shape},
};
use ryo_table::TableWrite as _;
const SOURCE: &str = "crates/ryo/crates/operators/src/domain/aggregate/service_test.rs";
fn counted(keys: &[&str]) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let call = OperatorCall::GroupCount(GroupCountArguments {
        from: 0.into(),
        keys: keys.iter().map(|key| (*key).to_owned().into()).collect(),
        count: "count".to_owned().into(),
        distinct: CountedRows::Every,
    });
    hosted_rowset(&call, &[(2, &[&[7, 9], &[7, 9], &[7, 9], &[7, 9]])])
}
#[test]
fn domain_aggregate_service_test_succeeds() {
    crate::cases::check(
        SOURCE,
        "count_retains_repeated_key_order",
        &vec![vec![9, 7, 9, 4]],
        &counted(&["1", "0", "1"]).unwrap(),
    );
    let mut writer = crate::test_tables::TestWriter::new(&numeric_shape(2));
    let source = crate::test_tables::TestTable::from_rows(&numeric_shape(0), &[&[]]);
    let keys: &[crate::test_tables::TestCursor<'_>] = &[];
    crate::operator_catalog::collections::operators::group_digest::item::write_digest(
        &source,
        0.into(),
        &[],
        keys,
        (-5_i64).cast_unsigned().into(),
        3_usize.into(),
        &mut writer,
    );
    crate::cases::check(
        SOURCE,
        "digest_precedes_count",
        &vec![vec![(-5_i64).cast_unsigned(), 3]],
        &writer.finish().rows_as_words(),
    );
    let expected = usize::try_from(i64::MAX).unwrap_or(usize::MAX);
    crate::cases::check(
        SOURCE,
        "count_saturates_at_signed_maximum",
        &u64::try_from(expected).unwrap(),
        &u64::from(crate::run::concepts::resources::service::count_word(
            usize::MAX.into(),
        )),
    );
}
#[test]
fn refuses() {
    let Err(OperatorFault::NoColumnNamed(detail)) = counted(&["4", "3"]) else {
        panic!("missing aggregate key must name its first unresolved column")
    };
    let crate::NoColumnNamedFault { name, shape } = *detail;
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
        &crate::test_dispatch::group_entered("operators.kernel.group-count")?,
    );
    crate::cases::check(
        source,
        "a_union_does_not_run_it",
        &false,
        &crate::test_dispatch::union_entered("operators.kernel.group-count")?,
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
        &crate::test_dispatch::group_entered("operators.kernel.group-count")?,
    );
    crate::cases::check(
        source,
        "a_projection_does_not_run_it",
        &false,
        &crate::test_dispatch::project_entered("operators.kernel.group-count")?,
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &super::item::GroupCount,
        crate::OperatorName::GroupCount,
        &[0],
        crate::cases::projected(&[
            ("key", ryo_table::CellKind::Number),
            ("count", ryo_table::CellKind::Number),
        ]),
        crate::cases::Recipe::Read,
    );
}
