//! Verify store packing independently of source-to-destination numbering.
use crate::support::stored_read::fake::StoredColumn;
use crate::support::tables::factory;
use crate::support::tables::fake::CountingStore;
use dhat::Profiler;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::{CellKind, PackedColumn};

/// Verify encoding widths, ownership transfer and a constant packing cost.
fn check_a_packed_table_reads_as_its_table() {
    fn send_sync_static<T>(_: &T)
    where
        T: Send + Sync + 'static,
    {
    }
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = factory::shape(&[CellKind::Number; 3]);
    for (sample, bytes) in [
        ([12, 12, 12], 0_usize),
        ([12, 13, 14], 0),
        ([12, 11, 12], 1),
        ([12, 268, 12], 2),
        ([12, 65_548, 12], 4),
    ] {
        let table = factory::written(&mut store, &factory::shape(&[CellKind::Symbol]), 3);
        let packed = store
            .pack(
                &table,
                1.into(),
                vec![PackedColumn::Translated(factory::numbers(&sample))],
            )
            .expect("translated column");
        for (idx, expected) in sample.into_iter().enumerate() {
            assert_eq!(
                packed.cell(factory::ord(idx).into(), 0.into()),
                expected.into()
            );
        }
        let measured = match &packed.0.payload[0] {
            StoredColumn::Constant(_) if sample[0] == sample[1] => 0,
            StoredColumn::Sequence(_) if sample[1] == sample[0] + 1 => 0,
            StoredColumn::Offsets(_, width, data) => {
                assert_eq!(data.len(), width * sample.len());
                *width
            }
            StoredColumn::Constant(_) | StoredColumn::Sequence(_) | StoredColumn::Words(_) => {
                usize::MAX
            }
        };
        assert_eq!(measured, bytes, "retained bytes per cell");
    }
    let mut baseline = None;
    for rows in [1000, 4000] {
        let table = factory::written(&mut store, &schema, rows);
        let before_live = crate::live_bytes();
        let mut words = vec![17.into(); rows];
        words[0] = u64::MAX.into();
        let pointer = words.as_ptr();
        let columns = vec![
            PackedColumn::Constant(u64::MAX.into()),
            PackedColumn::Original,
            PackedColumn::Translated(words),
        ];
        let before = crate::blocks();
        let packed = store
            .pack(&table, 3.into(), columns)
            .expect("complete columns");
        let delta = crate::blocks() - before;
        assert_eq!(
            *baseline.get_or_insert(delta),
            delta,
            "allocation count depends on columns"
        );
        send_sync_static(&packed);
        assert_eq!(packed.cell(3.into(), 0.into()), u64::MAX.into());
        assert_eq!(packed.cell(3.into(), 1.into()), 3.into());
        assert_eq!(packed.cell(3.into(), 2.into()), 17.into());
        assert!(
            matches!(&packed.0.payload[2], StoredColumn::Words(owned) if owned.as_ptr()==pointer)
        );
        drop(packed);
        assert_eq!(
            crate::live_bytes(),
            before_live,
            "dropping packed table at {rows} rows must release all packed heap bytes"
        );
        assert!(matches!(
            store.pack(&table, 3.into(), Vec::new()),
            Err(TableError::WrongColumnCount { .. })
        ));
        assert_eq!(
            store
                .pack(
                    &table,
                    3.into(),
                    vec![
                        PackedColumn::Original,
                        PackedColumn::Original,
                        PackedColumn::Translated(vec![])
                    ]
                )
                .expect_err("length mismatch"),
            TableError::UnequalColumnLengths
        );
    }
    drop((store, schema));
    assert_eq!(crate::live_bytes(), 0, "all table storage released");
}

ryo_replay::allocation_cases! {
    fn a_packed_table_reads_as_its_table() {
        check_a_packed_table_reads_as_its_table();
    }
}
