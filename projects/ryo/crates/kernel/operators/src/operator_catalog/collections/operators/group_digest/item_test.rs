//! Read complete digest/count rows in encounter order through a hosted source.
use crate::cases::Recipe;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::test_tables::{TestCursor, TestTable, TestWriter};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::GroupDigestArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    prepare::types::PlanInput, run::types::NodeTable, test_dispatch, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

const EXEC: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/digest/test.rs";
const REDUCTION: &str = "crates/ryo/crates/operators/src/domain/reduction/service_test.rs";
fn digest(input: &[&[u64]], column: &str, provide: bool) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "key".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "value".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let call = OperatorCall::GroupDigest(GroupDigestArguments {
        from: 0.into(),
        keys: vec!["key".to_owned().into()],
        distinct: column.to_owned().into(),
        digest: "digest".to_owned().into(),
        count: "count".to_owned().into(),
    });
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [if provide {
            PlanInput::Hosted(0.into())
        } else {
            PlanInput::Relation(0.into())
        }],
        std::slice::from_ref(&shape),
        Vec::new(),
        Off,
    )?;
    if provide {
        work.input.hosted.push(TestTable::from_rows(&shape, input));
    }
    let NodeTable::Materialized(output) = test_worker::execute(&mut work)? else {
        panic!("expected groups")
    };
    assert!(output.names().eq(["key", "digest", "count"]));
    Ok(output.rows_as_words())
}
#[test]
fn digest_succeeds() {
    for (label, input, expected, equal) in [
        (
            "one_row_per_group_with_a_digest_and_a_size",
            &[&[1, 10][..], &[1, 20], &[2, 30]][..],
            [(1, 2), (2, 1)],
            false,
        ),
        (
            "equal_sets_give_equal_digests_whatever_the_order_or_the_repeats",
            &[
                &[1, 10][..],
                &[1, 20],
                &[2, 20],
                &[2, 10],
                &[2, 10],
                &[2, 20],
            ][..],
            [(1, 2), (2, 2)],
            true,
        ),
        (
            "different_sets_give_different_digests",
            &[&[1, 10][..], &[1, 20], &[2, 10], &[2, 30]][..],
            [(1, 2), (2, 2)],
            false,
        ),
        (
            "a_set_of_one_value_is_not_a_set_of_two",
            &[&[1, 10][..], &[2, 10], &[2, 20]][..],
            [(1, 1), (2, 2)],
            false,
        ),
    ] {
        let actual = digest(input, "value", true).unwrap();
        let [first, second] = actual.as_slice() else {
            panic!("expected exactly two groups")
        };
        assert_eq!(first[1] == second[1], equal);
        crate::cases::check(
            EXEC,
            label,
            &expected,
            &[(first[0], first[2]), (second[0], second[2])],
        );
    }
}
#[test]
fn refuses() {
    crate::cases::check(
        EXEC,
        "digest_requires_its_real_provider",
        &OperatorFault::NotRun,
        &digest(&[&[1, 10], &[1, 20], &[2, 30]], "value", false).unwrap_err(),
    );
    let Err(OperatorFault::NoColumnNamed(detail)) = digest(&[&[1, 10]], "9", true) else {
        panic!("expected missing digest column")
    };
    let name = detail.name;
    crate::cases::check(
        EXEC,
        "a_column_the_input_lacks_is_refused",
        &"9",
        &name.as_ref(),
    );
}
#[test]
fn domain_reduction_service_test_succeeds() {
    let actual = digest(
        &[
            &[3, 3],
            &[3, 1],
            &[3, 3],
            &[3, 2],
            &[9, 2],
            &[9, 3],
            &[9, 1],
        ],
        "value",
        true,
    )
    .unwrap();
    assert_eq!(actual.len(), 2);
    assert_eq!(actual[0][0], 3);
    assert_eq!(actual[1][0], 9);
    assert_eq!(actual[0][2], 3);
    assert_eq!(actual[1][2], 3);
    crate::cases::check(
        REDUCTION,
        "a_digest_counts_each_distinct_hash_once",
        &actual[0][1],
        &actual[1][1],
    );
}

/// Preserve the three exact digest bit patterns of the former full run owner.
#[test]
fn historical_group_digest() {
    let values = digest(
        &[&[1, 7], &[2, 9], &[1, 8], &[1, 7], &[2, 9], &[3, 4]],
        "value",
        true,
    )
    .unwrap();
    let signed: Vec<_> = values
        .iter()
        .flat_map(|row| row.iter().map(|value| value.cast_signed()))
        .collect();
    crate::cases::check(
        "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/kinds/test.rs",
        "a_group_digest_is_the_row_meaning_s",
        &vec![
            1,
            -5_686_229_789_459_316_394,
            2,
            2,
            -5_928_100_084_692_852_672,
            1,
            3,
            7_069_949_220_488_350_037,
            1,
        ],
        &signed,
    );
}
#[test]
fn repeated_number_or_spelling_keeps_one_digest() -> Result<(), OperatorFault> {
    let fixture_words = ryo_symbols::factory::new(Off);
    let numeric = digest(&[&[0, 7], &[1, 7]], "value", true)?;
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let first_id = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"a".as_slice().into()),
    ));
    let second_id = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"b".as_slice().into()),
    ));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "key".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "value".to_owned().into(),
            kind: CellKind::Symbol,
        },
    ]);
    let table = TestTable::from_rows(&shape, &[&[0, first_id], &[1, first_id], &[2, second_id]]);
    let call = OperatorCall::GroupDigest(GroupDigestArguments {
        from: 0.into(),
        keys: vec!["key".to_owned().into()],
        distinct: "value".to_owned().into(),
        digest: "digest".to_owned().into(),
        count: "count".to_owned().into(),
    });
    let mut worker = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&call, &[PlanInput::Supplied(0.into())])],
        &[shape],
        vec![table],
        Off,
        dictionary,
    )?;
    let records = crate::test_streams::output(&mut worker, 0)?;
    assert_eq!(records.len(), 3);
    crate::cases::check(
        REDUCTION,
        "a_value_hashes_alike_every_time",
        &(true, true, false),
        &(
            numeric[0][1] == numeric[1][1],
            records[0][1] == records[1][1],
            records[0][1] == records[2][1],
        ),
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(GroupDigest, super::factory::new),
        OperatorName::GroupDigest,
        &[0],
        crate::cases::projected(&[
            ("key", CellKind::Number),
            ("digest", CellKind::Number),
            ("count", CellKind::Number),
        ]),
        Recipe::Read,
    );
}

/// Exercise the digest writer for the historical aggregate field-order contract.
pub(crate) fn check_digest_order(source_path: &str) {
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(2));
    let source = TestTable::from_rows(&test_dispatch::numeric_shape(0), &[&[]]);
    let keys: &[TestCursor<'_>] = &[];
    RowWriteServicePort::project_row(
        &mut writer,
        column_access::new(&source.reader()).with_count(
            0.into(),
            &[],
            keys,
            Some((-5_i64).cast_unsigned().into()),
            3_usize.into(),
        ),
    );
    crate::cases::check(
        source_path,
        "digest_precedes_count",
        &vec![vec![(-5_i64).cast_unsigned(), 3]],
        &writer.finish().rows_as_words(),
    );
}
