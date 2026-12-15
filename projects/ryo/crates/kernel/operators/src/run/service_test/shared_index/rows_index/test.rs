//! Original whole-row differences and the store boundary that replaced the named index pools.
#![cfg(test)]
use crate::run::service::{ended, table};
use crate::test_probes::{FILES, filter, indexed_inputs, indexed_worker, set};
use crate::test_streams::{node, output, relation};
use crate::{Function, NodeTable, OperatorCall};
const ORIGINAL: &str = "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/shared_index/rows_index/test.rs";
const KEYED: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/keyed_rows/value_test.rs";
const INDEX: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/shared_index/value_test.rs";
#[test]
fn whole_rows() {
    let make = |other| {
        vec![
            (filter(Function::StartsWith, "n1"), vec![relation()]),
            (filter(Function::StartsWith, "n2"), vec![relation()]),
            (OperatorCall::Difference(set()), vec![relation(), node(0)]),
            (OperatorCall::Difference(set()), vec![node(1), node(other)]),
            (filter(Function::StartsWith, "n1"), vec![relation()]),
        ]
    };
    let sequential = make(0);
    let mut worker = indexed_worker(&sequential, FILES[0], true);
    let mut count = 0_usize;
    for (index, names) in FILES.into_iter().enumerate() {
        if index > 0 {
            let shape = crate::prepare::service::shape(&worker.plan, 0.into());
            worker.input.tables = indexed_inputs(names, shape, true);
        }
        let expected: Vec<_> = names
            .iter()
            .enumerate()
            .filter(|(_, n)| **n != "n1")
            .map(|(n, _)| u64::try_from(n).unwrap())
            .collect();
        let n2 = names
            .iter()
            .enumerate()
            .filter(|(_, n)| **n == "n2")
            .map(|(n, _)| u64::try_from(n).unwrap())
            .collect::<Vec<_>>();
        let mut separate = indexed_worker(&sequential, names, true);
        let mut warm_steps = Vec::new();
        for (target, ids) in [(2, expected), (3, n2)] {
            let before = u64::from(crate::run::service::counts(&worker.worker).step_runs);
            let result = output(&mut worker, target).unwrap();
            warm_steps
                .push(u64::from(crate::run::service::counts(&worker.worker).step_runs) - before);
            assert_eq!(result.iter().map(|row| row[0]).collect::<Vec<_>>(), ids);
            let cold = output(&mut separate, target).unwrap();
            assert_eq!(result, cold);
            count += result.len();
            ended(&mut separate.worker);
        }
        let right = table(&worker.worker, 0.into());
        if index == 0 {
            let NodeTable::Materialized(rhs) = right else {
                panic!("missing right rows")
            };
            assert!(
                rhs.reader()
                    .postings()
                    .iter()
                    .all(|slot| slot.get().is_none())
            );
            crate::cases::check(
                ORIGINAL,
                "two_differences_of_one_right_share_one_rows_index",
                &vec![2_u64, 2],
                &warm_steps,
            );
        } else {
            assert!(matches!(right, NodeTable::Empty));
        }
        let before = worker.worker.as_ref().store.pooled_tables();
        ended(&mut worker.worker);
        assert!(worker.worker.as_ref().store.pooled_tables() > before);
    }
    crate::cases::check(
        ORIGINAL,
        "a_shared_rows_index_answers_what_its_own_index_answers",
        &8,
        &count,
    );
}

#[test]
fn recycled_membership() {
    use crate::PlanInput;
    use crate::test_tables::TestTable;
    use ryo_table::{table::types::RowHit, table_read::interface::TableReadServicePort as _};
    let shape = crate::test_dispatch::numeric_shape(2);
    let physical = |data: &[[u64; 2]]| {
        TestTable::from_rows(
            &shape,
            &data.iter().map(<[_; 2]>::as_slice).collect::<Vec<_>>(),
        )
    };
    let call = OperatorCall::Difference(set());
    let values = (0..64_u64).map(|key| [key, key + 1]).collect::<Vec<_>>();
    let mut work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &call,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[shape.clone(), shape.clone()],
        vec![physical(&values), physical(&[])],
        instrumentation::Off,
    )
    .unwrap();
    let NodeTable::Materialized(first) = crate::test_worker::execute(&mut work).unwrap() else {
        panic!("first difference missing")
    };
    let room = first_membership(&first, &values);
    drop(first);
    ended(&mut work.worker);
    crate::cases::check(
        INDEX,
        "a_rows_index_is_given_back_to_the_row_set_pool",
        &1,
        &work.worker.as_ref().store.pooled_tables(),
    );
    work.input.tables = vec![physical(&[[7, 99], [7, 42]]), physical(&[[7, 8]])];
    let NodeTable::Materialized(second) = crate::test_worker::execute(&mut work).unwrap() else {
        panic!("second difference missing")
    };
    assert_eq!(second.rows_as_words(), [vec![7, 99], vec![7, 42]]);
    assert_eq!(work.worker.as_ref().store.pooled_tables(), 0);
    let clean = second
        .reader()
        .postings()
        .iter()
        .all(|slot| slot.get().is_none());
    crate::cases::check(
        KEYED,
        "a_cleared_table_holds_nothing_and_keeps_its_room",
        &(true, true),
        &(clean, second.first_column_capacity() >= room),
    );
    crate::cases::check(
        INDEX,
        "an_index_given_back_holds_nothing_for_the_next_file",
        &RowHit::Miss,
        &whole(&second, 7, 8),
    );
    assert_eq!(whole(&second, 7, 99), RowHit::Hit);
    let same_key = second.reader().rows_of(0.into(), 7.into()).0.len();
    crate::cases::check(
        INDEX,
        "keyed_rows_readied_as_a_row_set_give_their_room_to_the_keyed_pool",
        &2,
        &same_key,
    );
    drop(second);
    ended(&mut work.worker);
    crate::cases::check(
        INDEX,
        "a_keyed_index_is_given_back_to_the_keyed_pool",
        &1,
        &work.worker.as_ref().store.pooled_tables(),
    );
    work.input.tables = vec![physical(&[[7, 99], [7, 42]]), physical(&[[7, 42], [7, 99]])];
    crate::cases::check(
        INDEX,
        "a_files_end_empties_the_index_it_opened_and_lists_none",
        &Ok(Vec::new()),
        &output(&mut work, 0),
    );
    ended(&mut work.worker);
    work.input.tables = vec![physical(&[[7, 10], [7, 11]]), physical(&[[7, 11]])];
    let NodeTable::Materialized(last) = crate::test_worker::execute(&mut work).unwrap() else {
        panic!("last difference missing")
    };
    assert_eq!(last.rows_as_words(), [vec![7, 10]]);
    assert!(last.first_column_capacity() >= room);
    crate::cases::check(
        ORIGINAL,
        "a_whole_row_probe_readies_a_row_set_from_its_pool",
        &(RowHit::Hit, RowHit::Miss),
        &(whole(&last, 7, 10), whole(&last, 7, 99)),
    );
}
fn whole(
    table: &crate::test_tables::TestTable,
    key: u64,
    value: u64,
) -> ryo_table::table::types::RowHit {
    use ryo_table::{
        column_read::interface::ColumnReadServicePort as _,
        table::types::{CellWord, RowHit},
        table_columns::interface::TableColumnsServicePort as _,
        table_read::interface::TableReadServicePort as _,
    };
    let reader = table.reader();
    let payload = reader.column(1.into());
    if reader
        .find(0.into(), key.into())
        .any(|row| payload.at(row) == CellWord::from(value))
    {
        RowHit::Hit
    } else {
        RowHit::Miss
    }
}

fn first_membership(first: &crate::test_tables::TestTable, values: &[[u64; 2]]) -> usize {
    use ryo_table::table::types::RowHit;
    assert_eq!(
        first.rows_as_words(),
        values.iter().map(|row| row.to_vec()).collect::<Vec<_>>()
    );
    let room = first.first_column_capacity();
    assert!(room >= 64);
    for key in 0..64_u64 {
        assert_eq!(whole(first, key, key + 1), RowHit::Hit);
    }
    assert_eq!(whole(first, 7, 8), RowHit::Hit);
    assert_eq!(whole(first, 7, 0), RowHit::Miss);
    crate::cases::check(
        INDEX,
        "an_index_opened_twice_in_a_file_is_listed_once",
        &1,
        &first
            .reader()
            .postings()
            .iter()
            .filter(|slot| slot.get().is_some())
            .count(),
    );

    room
}
