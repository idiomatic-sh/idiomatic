//! The original equality and key cases, through stored postings and borrowed row keys.
#![cfg(test)]
use super::interface::RowGroupsServicePort as _;
use super::schema::{DistinctRows, Occurrence};
use crate::compare::service_test::comparators::fixtures::PureComparison;
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::service_test as grouping;
use crate::test_tables::TestTable;
use crate::{
    compare::types::Comparator, operator_catalog::errors::OperatorFault, prepare::types::PlanInput,
    run::types::NodeTable, test_dispatch, test_streams, test_worker,
};
use instrumentation::Off;
use rustc_hash::FxHasher;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::row_lookup::interface::RowLookupServicePort as _;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as _;
use std::collections::BTreeSet;
use std::hash::Hasher as _;

const EQUALITY: &str = "crates/ryo/crates/derived/src/domain/equality/service_test.rs";
const KEYS: &str = "crates/ryo/crates/derived/src/domain/key/service_test.rs";
#[test]
fn posting_rows() {
    let groups = super::factory::new(Off, ProjectWriter::default());
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[5], &[6], &[5]]);
    let reader = table.reader();
    let first_key = reader.rows_of(0.into(), 5.into()).0;
    let second_key = reader.rows_of(0.into(), 6.into()).0;
    let found = [first_key, second_key]
        .map(|items| items.iter().copied().map(u32::from).collect::<Vec<_>>());
    crate::cases::check(
        EQUALITY,
        "every_row_is_indexed_and_chained",
        &[vec![0, 2], vec![1]],
        &found,
    );
    let cols = [reader.column(0.into())];
    let hashes = [0, 1, 2].map(|at| grouping::project_keys(&groups, &cols).row_hash(at.into()).0);
    assert_eq!(hashes[0], hashes[2]);
    crate::cases::check(
        EQUALITY,
        "equal_keys_share_one_hash",
        &2,
        &hashes.into_iter().collect::<BTreeSet<_>>().len(),
    );
    let grown = TestTable::from_rows(&shape, &[&[1], &[2], &[3], &[4]]);
    let grown_reader = grown.reader();
    let distinct_cols = [grown_reader.column(0.into())];
    let mut scratch = DistinctRows::default();
    for row in 0_u32..4 {
        assert_eq!(
            grouping::project_keys(&groups, &distinct_cols).first(&mut scratch, row.into()),
            Occurrence::First
        );
    }
    let capacity = scratch.slots.capacity();
    assert!(capacity >= 4);
    groups.reset_distinct(&mut scratch);
    assert_eq!(
        grouping::project_keys(&groups, &distinct_cols).first(&mut scratch, 0.into()),
        Occurrence::First
    );
    crate::cases::check(
        EQUALITY,
        "a_recycled_index_keeps_the_capacity_it_grew",
        &capacity,
        &scratch.slots.capacity(),
    );
}

#[test]
fn absent_column_is_refused() {
    let shape = test_dispatch::numeric_shape(1);
    let projection = test_streams::project(&["4"]);
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &projection,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape),
        vec![TestTable::from_rows(&shape, &[&[1]])],
        Off,
    )
    .unwrap();
    let Err(OperatorFault::NoColumnNamed(detail)) = test_worker::execute(&mut work) else {
        panic!("missing column must refuse before scanning")
    };
    let name = detail.name;
    crate::cases::check(
        EQUALITY,
        "a_column_the_rows_lack_is_refused",
        &"4",
        &name.as_ref(),
    );
}

#[test]
fn word_keys() -> Result<(), OperatorFault> {
    let groups = super::factory::new(Off, ProjectWriter::default());
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[1]]);
    let mut worker = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &test_streams::extend(vec![("signed", test_streams::number(-1))]),
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![table],
        Off,
    )?;
    let NodeTable::Materialized(output) = test_worker::execute(&mut worker)? else {
        panic!("expected extended table")
    };
    let extended = output.reader();
    let signed = extended.column(1.into()).at(0.into());
    crate::cases::check(
        KEYS,
        "a_negative_number_is_its_twos_complement_word",
        &u64::MAX,
        &u64::from(signed),
    );
    let one = || Scalar::Value(CellKind::Number, 1.into());
    let equal = Scalar::Compare(Comparator::Equal, Box::new(one()), Box::new(one()));
    let raised = PureComparison(crate::compare::factory::new(
        crate::builder::native_evaluation(&Off),
        Off,
    ))
    .projected_pure(
        &equal,
        &[vec![extended.column(0.into())]],
        &[0.into()],
        &mut worker.context,
    )?;
    crate::cases::check(
        KEYS,
        "a_raised_flag_is_the_word_one",
        &1,
        &u64::from(raised),
    );
    let row = TestTable::from_rows(&test_dispatch::numeric_shape(2), &[&[4, u64::from(raised)]]);
    let view = row.reader();
    let number = view.column(0.into());
    let flag = view.column(1.into());
    let mut standard = FxHasher::default();
    standard.write_u64(1);
    crate::cases::check(
        KEYS,
        "mixing_one_into_zero_is_the_standard_fx_hash_of_one",
        &standard.finish(),
        &grouping::project_keys(&groups, &[flag])
            .row_hash(0.into())
            .0,
    );
    let all = view.all_columns()?;
    crate::cases::check(
        KEYS,
        "a_whole_row_hashes_as_all_of_its_columns",
        &grouping::project_keys(&groups, all.as_ref())
            .row_hash(0.into())
            .0,
        &grouping::project_keys(&groups, &[number, flag])
            .row_hash(0.into())
            .0,
    );
    // A zero-width key has no words. A present all-ones word remains distinct from zero.
    let empty = &all.as_ref()[..0];

    let lookup = ryo_table::factory::new(Off, IndexSpare::default()).row_lookup();
    let zero = lookup.key_of(std::iter::empty());
    assert_ne!(
        u64::from(zero),
        u64::from(lookup.key_of([signed].into_iter()))
    );
    crate::cases::check(
        KEYS,
        "an_absent_cell_hashes_as_the_zero_word",
        &0,
        &grouping::project_keys(&groups, empty).row_hash(0.into()).0,
    );
    Ok(())
}
