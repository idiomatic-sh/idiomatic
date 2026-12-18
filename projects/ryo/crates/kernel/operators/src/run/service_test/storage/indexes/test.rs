//! Exchange real worker handles and probe their posting lists across release and reuse.
#![cfg(test)]
use crate::cases;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::run::types::FactRows;
use crate::run::types::FileBuffers;
use crate::run::types::NodeRows;
use crate::test_dispatch;
use crate::test_streams;
use crate::test_streams::{node, relation};
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

const BUFFER: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value_test.rs";
const SCRATCH: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/stream_scratch/value_test.rs";
const FACT: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/fact_rows/value_test.rs";
const METER: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/worker_meters/value_test.rs";

#[test]
fn lent_and_refused() {
    let mut work = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(test_streams::all_selected(), vec![relation()])],
        &["one"],
        [("one", 1)],
        Off,
    )
    .unwrap();
    work.input.tables = vec![TestTable::from_rows(&test_dispatch::numeric_shape(0), &[])];
    let FactRows::Lent(empty) = work.input.facts(0.into()) else {
        panic!("zero-width table was refused")
    };
    cases::check(
        FACT,
        "lent_rows_answer_their_columns",
        &0,
        &usize::from(empty.width()),
    );
    let FactRows::Refused(reason) = work.input.facts(1.into()) else {
        panic!("missing lender supplied rows")
    };
    cases::check(
        FACT,
        "refused_rows_answer_no_columns",
        &OperatorFault::NotRun,
        &reason,
    );
}

#[test]
fn file_disposes_materialized_nodes() {
    let mut work = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(test_streams::all_selected(), vec![relation()])],
        &["one"],
        [("one", 1)],
        Off,
    )
    .unwrap();
    cases::check(
        BUFFER,
        "a_node_never_run_has_no_rows",
        &true,
        &matches!(work.worker.rows(0.into()), NodeRows::Absent),
    );
    assert_eq!(test_streams::output(&mut work, 0).unwrap().len(), 1);
    assert!(matches!(
        work.worker.rows(0.into()),
        NodeRows::Materialized(_)
    ));
    let before = work.worker.as_ref().pooled_tables();
    work.worker.ended();
    cases::check(
        BUFFER,
        "a_released_node_has_no_rows",
        &true,
        &matches!(work.worker.rows(0.into()), NodeRows::Absent),
    );
    cases::check(
        BUFFER,
        "a_released_nodes_table_goes_to_the_pool",
        &1,
        &(work.worker.as_ref().pooled_tables() - before),
    );
}

fn exchange(size: usize, room: usize) -> (usize, usize, usize) {
    let shape = test_dispatch::numeric_shape(1);
    let mut worker = FileBuffers::from(Store::<false>::default());
    let mut before = worker.store.write(&shape, room.into());
    for _ in 0..size {
        before.row(&[1.into()]);
    }
    let first = before.finish();
    assert!(first.first_column_capacity() >= room);
    assert_eq!(first.reader().rows_of(0.into(), 1.into()).0.len(), size);
    let visible = first.clone();
    worker.store.release(first);
    assert_eq!(
        worker.store.pooled_tables(),
        0,
        "aliased index must stay attached to original rows"
    );
    assert_eq!(visible.reader().rows_of(0.into(), 1.into()).0.len(), size);
    worker.store.release(visible);
    assert_eq!(worker.store.pooled_tables(), 1);
    let mut fresh = worker.store.write(&shape, 1.into());
    fresh.row(&[2.into()]);
    let rebuilt = fresh.finish();
    let prior = rebuilt
        .reader()
        .postings()
        .iter()
        .filter(|slot| slot.get().is_some())
        .count();
    (
        prior,
        rebuilt.reader().rows_of(0.into(), 1.into()).0.len(),
        rebuilt.reader().rows_of(0.into(), 2.into()).0.len(),
    )
}

#[test]
fn reissued_table_rebuilds_its_indices() {
    for (source, label, size, room) in [
        (
            BUFFER,
            "a_table_too_large_is_dropped_not_pooled",
            1,
            (1 << 17_u32) + 1,
        ),
        (BUFFER, "a_released_shared_index_holds_no_room", 8, 8),
        (
            BUFFER,
            "a_released_shared_index_past_kept_room_is_dropped_not_pooled",
            100 << 10_u32,
            100 << 10_u32,
        ),
        (
            BUFFER,
            "a_files_end_gives_the_workers_own_index_second_and_repeats_to_their_pools",
            64,
            64,
        ),
        (
            SCRATCH,
            "a_files_end_gives_each_stages_index_and_repeats_to_the_pool",
            1 << 10_u32,
            1 << 10_u32,
        ),
        (
            SCRATCH,
            "a_files_end_gives_a_stages_rows_index_to_the_row_set_pool",
            1 << 9_u32,
            1 << 9_u32,
        ),
    ] {
        cases::check(source, label, &(0, 0, 1), &exchange(size, room));
    }
}

#[test]
fn simultaneous_index_owners_release_independently() {
    let mut worker = FileBuffers::from(Store::<false>::default());
    let shape = test_dispatch::numeric_shape(1);
    let kept: Vec<_> = (0..1_000_u64)
        .map(|key| {
            let value = TestTable::from_rows(&shape, &[&[key]]);
            assert_eq!(value.reader().rows_of(0.into(), key.into()).0.len(), 1);
            worker.store.release(value.clone());
            value
        })
        .collect();
    assert_eq!(worker.store.pooled_tables(), 0);
    let found_before_release = kept
        .into_iter()
        .enumerate()
        .map(|(key, value)| {
            let len = value
                .reader()
                .rows_of(0.into(), u64::try_from(key).unwrap().into())
                .0
                .len();
            worker.store.release(value);
            len
        })
        .sum::<usize>();
    cases::check(
        BUFFER,
        "a_worker_keeps_at_most_pool_indexes_past_a_file",
        &1_000,
        &found_before_release,
    );
}

#[test]
fn whole_chain_and_end() {
    for (size, label) in [
        (
            1 << 16_u32,
            "a_settled_stage_keeps_no_more_room_than_the_bound",
        ),
        (1 << 12_u32, "a_settled_stage_keeps_room_within_the_bound"),
        (
            1 << 14_u32,
            "a_streamed_stage_keeps_at_most_kept_room_past_a_file",
        ),
    ] {
        let calls = [
            (test_streams::all_selected(), vec![relation()]),
            (test_streams::project(&["node"]), vec![node(0)]),
        ];
        let mut work = test_streams::file(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &calls,
            &["one"],
            std::iter::repeat_n(("one", 1), size),
            Off,
        )
        .unwrap();
        let answer = test_streams::output(&mut work, 1).unwrap();
        assert_eq!(answer.len(), size);
        assert!(
            answer
                .iter()
                .zip(0_u64..)
                .all(|(row, expected)| row.as_slice() == [expected])
        );
        work.worker.ended();
        let absent = [0, 1].map(|n| matches!(work.worker.rows(n.into()), NodeRows::Absent));
        cases::check(SCRATCH, label, &[true, true], &absent);
    }
}

#[test]
fn released_worker_tables_leave_no_phantom_rows() {
    // Observe held contents directly. The legacy mutable peak meter has no public successor.
    let shape = test_dispatch::numeric_shape(1);
    for (actions, label, expected) in [
        (
            &[3_i32, 2_i32, -3_i32, 1_i32][..],
            "the_peak_is_the_most_rows_held_at_once",
            (3, 3, 5),
        ),
        (
            &[2_i32, -5_i32][..],
            "a_drop_of_more_rows_than_held_leaves_none",
            (1, 0, 2),
        ),
    ] {
        let mut worker = FileBuffers::from(Store::<false>::default());
        let mut held = Vec::<TestTable>::new();
        let mut formed = 0_usize;
        let mut peak = 0;
        let live = |tables: &[TestTable]| {
            tables
                .iter()
                .map(|table| usize::from(table.rows()))
                .sum::<usize>()
        };
        for &action in actions {
            if action > 0_i32 {
                let mut out = worker
                    .store
                    .write(&shape, usize::try_from(action).unwrap().into());
                for _ in 0_i32..action {
                    out.row(&[1.into()]);
                }
                held.push(out.finish());
                formed += 1;
            } else {
                let mut dropping = usize::try_from(action.unsigned_abs()).unwrap();
                while dropping > 0 && !held.is_empty() {
                    let value = held.remove(0);
                    dropping = dropping.saturating_sub(usize::from(value.rows()));
                    worker.store.release(value);
                }
            }
            peak = peak.max(live(&held));
        }
        cases::check(METER, label, &expected, &(formed, live(&held), peak));
    }
}
