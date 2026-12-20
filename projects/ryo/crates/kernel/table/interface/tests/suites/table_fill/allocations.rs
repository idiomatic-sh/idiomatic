//! Exercises fill behavior through the table ports.
use crate::support::tables::factory;
use crate::support::tables::fake::CountingStore;
use dhat::Profiler;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// A warmed fill must reuse all payload buffers across both sizes.
fn check_a_fill_reuses_its_spare() {
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = factory::shape(&[CellKind::Number, CellKind::Span, CellKind::Flag]);
    let mut metadata = None;
    for count in [1000, 4000] {
        let col = vec![7.into(); count];
        let first = factory::fill(&mut store, &schema, &[col.clone(), col.clone(), col])
            .expect("valid warm fill");
        let buffers = [first.payload(0), first.payload(1), first.payload(2)];
        store.release(first);
        let mut writer = store.write_filled(&schema);
        let retained = crate::live_bytes();
        let before = crate::blocks();
        for _ in 0_i32..3_i32 {
            let mut cells = TableFillServicePort::take(&mut writer);
            assert!(
                buffers.contains(&(cells.0.as_ptr(), cells.0.capacity())),
                "same payload allocation"
            );
            cells.0.resize(count, 7.into());
            TableFillServicePort::column(&mut writer, cells);
        }
        assert_eq!(crate::blocks(), before, "take/submit warm payload");
        assert_eq!(
            crate::live_bytes(),
            retained,
            "operation retains no new payload"
        );
        let metadata_start = crate::blocks();
        let table = writer.filled().expect("valid fill");
        let delta = crate::blocks() - metadata_start;
        if let Some(small) = metadata {
            assert_eq!(delta, small, "metadata allocations independent of rows");
        }
        metadata = Some(delta);
        assert!(delta <= 5, "per-table metadata bounded by width");
        store.release(table);
    }
    drop((store, schema));
    assert_eq!(crate::live_bytes(), 0, "all table storage released");
}

/// Translation installs a single buffer at each access threshold.
fn check_a_filled_node_or_symbol_column_is_translated_once() {
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = factory::shape(&[CellKind::Node, CellKind::Symbol, CellKind::Symbol]);
    let fact = factory::fill(
        &mut store,
        &schema,
        &[
            vec![((1_u64 << 32_i32) | 7).into(); 128],
            vec![0.into(); 128],
            vec![1.into(); 128],
        ],
    )
    .expect("valid fill");
    store.bind_words(&fact, factory::dictionary());
    let row = store.read(&fact);
    for (column, expected) in [(0, 7), (1, 11)] {
        let before = crate::blocks();
        for _ in 0_i32..15_i32 {
            assert_eq!(
                row.cell(0.into(), column.into()),
                expected.into(),
                "uncached translation"
            );
        }
        assert_eq!(crate::blocks(), before, "below scalar threshold");
        assert!(!fact.translated(slot_usize(column)), "not yet installed");
        assert_eq!(
            row.cell(1.into(), column.into()),
            expected.into(),
            "threshold read"
        );
        assert_eq!(crate::blocks(), before + 1, "one translation buffer");
        for index in 0..128 {
            assert_eq!(
                row.column(column.into()).at(index.into()),
                expected.into(),
                "cached cursor"
            );
        }
        assert_eq!(crate::blocks(), before + 1, "one installation");
    }
    assert!(!fact.translated(2), "unread column remains raw");
    let before = crate::blocks();
    for _ in 0_i32..15_i32 {
        let _value = row.cell(0.into(), 2.into());
    }
    for _ in 0_i32..16_i32 {
        let _cursor = row.column(2.into());
    }
    assert_eq!(
        crate::blocks(),
        before,
        "31 mixed asks before cursor threshold"
    );
    let _cursor = row.column(2.into());
    assert_eq!(
        crate::blocks(),
        before + 1,
        "cursor threshold uses shared count"
    );
}

/// Convert a known fixture ordinal to a pointer index.
fn slot_usize(count: u32) -> usize {
    usize::try_from(count).expect("fits fixture")
}

ryo_replay::allocation_cases! {
    fn a_fill_reuses_its_spare() {
        check_a_fill_reuses_its_spare();
    }

    fn a_filled_node_or_symbol_column_is_translated_once() {
        check_a_filled_node_or_symbol_column_is_translated_once();
    }
}
