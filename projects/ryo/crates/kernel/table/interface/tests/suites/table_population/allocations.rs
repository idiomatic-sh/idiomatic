//! Exercises fill behavior through the table ports.
use crate::support::tables::factory;
use crate::support::tables::fake::{CountingStore, sum_rows};
use dhat::{HeapStats, Profiler};
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::CellKind;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// Read the population without copying any stored piece.
fn check_a_population_reads_its_pieces_in_file_order() {
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = factory::shape(&[CellKind::Number]);
    let first = factory::piece(&mut store, &schema, 0, &[&[7], &[5]]);
    let second = factory::piece(&mut store, &schema, 1, &[&[11]]);
    let pop = store
        .population(&schema, &[&first, &second])
        .expect("consistent pieces");
    factory::assert_rows(&store.read(&pop), &[&[7], &[5], &[11]]);
    let other = factory::shape(&[CellKind::Flag]);
    let wrong = factory::piece(&mut store, &other, 1, &[]);
    assert_eq!(
        store
            .population(&schema, &[&wrong, &first])
            .expect_err("provider conflict"),
        TableError::ProviderShapesDiffer {
            existing: other.clone(),
            incoming: schema.clone()
        },
        "precedence includes empty first"
    );
    assert_eq!(
        store
            .population(&schema, &[&wrong])
            .expect_err("step mismatch"),
        TableError::ShapesDiffer,
        "agreeing provider"
    );
    let zero = store.population(&schema, &[]).expect("empty population");
    assert_eq!(
        usize::from(store.read(&zero).width()),
        1,
        "zero pieces retain prepared width"
    );
    assert_eq!(
        sum_rows(usize::MAX, 1),
        Err(TableError::TooManyRows),
        "checked total"
    );
    #[cfg(target_pointer_width = "64")]
    assert_eq!(
        sum_rows(usize::try_from(u32::MAX).expect("wide address space"), 1),
        Ok(1_usize << 32_i32),
        "larger than posting ordinal"
    );
    let mut baseline = None;
    for count in [1000, 100_000] {
        let source = factory::written(&mut store, &schema, count);
        let block = store
            .pack(
                &source,
                3.into(),
                vec![ryo_table::table::types::PackedColumn::Original],
            )
            .expect("carry");
        let before = HeapStats::get();
        let population = store
            .population(&schema, &[&block, &block])
            .expect("shared pieces");
        let after = HeapStats::get();
        let allocation = (
            after.total_blocks - before.total_blocks,
            after.total_bytes - before.total_bytes,
        );
        if let Some(small) = baseline {
            assert_eq!(allocation, small, "fixed-piece allocation bytes and blocks");
        }
        baseline = Some(allocation);
        assert_eq!(
            usize::from(store.read(&population).rows()),
            2 * count,
            "population length"
        );
        store.release(population);
        let after_release = HeapStats::get();
        assert_eq!(
            after_release.curr_bytes, before.curr_bytes,
            "releasing population must return retained heap bytes to baseline: before={} after_fill={} after_release={}",
            before.curr_bytes, after.curr_bytes, after_release.curr_bytes,
        );
    }
}

ryo_replay::allocation_cases! {
    fn a_population_reads_its_pieces_in_file_order() {
        check_a_population_reads_its_pieces_in_file_order();
    }
}
