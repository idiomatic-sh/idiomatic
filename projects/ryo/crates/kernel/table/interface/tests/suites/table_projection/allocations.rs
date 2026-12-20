//! Exercises projection behavior through the table ports.
use crate::support::table_read::fake::LocalTable;
use crate::support::tables::factory;
use crate::support::tables::fake::CountingStore;
use dhat::Profiler;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::CellColumn;
use ryo_table::table::types::{CellKind, RowNumber, WordBinding};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::Cell;
use std::rc::Rc;

/// Measure scalar and computed tails on reused projection buffers.
fn check_constant_extend_reuses_room() {
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = factory::shape(&[CellKind::Number; 2]);
    let table = factory::written(&mut store, &factory::shape(&[CellKind::Number]), 1000);
    for pass in 0_i32..3_i32 {
        let before_live = crate::live_bytes();
        let source = store.read(&table);
        let mut writer = store.write_prefix(&schema, source.width(), source.rows());
        writer.append(
            factory::projection(
                &source,
                (0..factory::ord(usize::from(source.width()))).map(Into::into),
                (0..factory::ord(usize::from(source.rows()))).map(Into::into),
            ),
            source.rows(),
        );
        let before = crate::blocks();
        let mut tail = TableFillServicePort::take(&mut writer);
        tail.0.resize(1000, 19.into());
        TableWriteServicePort::column(&mut writer, tail);
        if pass != 0_i32 {
            assert_eq!(crate::blocks(), before, "warm constant tail");
        }
        let out = writer.finish();
        store.release(out);
        if pass != 0_i32 {
            assert_eq!(
                crate::live_bytes(),
                before_live,
                "warm constant extend must not retain heap bytes after release"
            );
        }
    }
    for count in [1_000_usize, 4_000] {
        let span_shape = factory::shape(&[CellKind::Span]);
        let mut source = store.write(&span_shape, count.into());
        for ordinal in 0..factory::ord(count) {
            let start = u64::from(ordinal);
            source.row(&[((start << 32_u32) | (start + 7)).into()]);
        }
        let spans = source.finish();
        let output = factory::shape(&[CellKind::Span, CellKind::Number, CellKind::Number]);
        let read = store.read(&spans);
        let mut writer = store.write_prefix(&output, read.width(), read.rows());
        writer.append(
            factory::projection(
                &read,
                (0..factory::ord(usize::from(read.width()))).map(Into::into),
                (0..factory::ord(usize::from(read.rows()))).map(Into::into),
            ),
            read.rows(),
        );
        let cursor = read.column(0.into());
        let start_blocks = crate::blocks();
        let starts = (0..factory::ord(count))
            .map(|row| (u64::from(cursor.at(row.into())) >> 32_u32).into())
            .collect();
        TableWriteServicePort::column(&mut writer, CellColumn(starts));
        assert_eq!(
            crate::blocks() - start_blocks,
            1,
            "one computed start column at {count} rows"
        );
        let end_blocks = crate::blocks();
        let ends = (0..factory::ord(count))
            .map(|row| (u64::from(cursor.at(row.into())) & u64::from(u32::MAX)).into())
            .collect();
        TableWriteServicePort::column(&mut writer, CellColumn(ends));
        assert_eq!(
            crate::blocks() - end_blocks,
            1,
            "one computed end column at {count} rows"
        );
        let result = writer.finish();
        let result_read = store.read(&result);
        for ordinal in 0..factory::ord(count) {
            let row = RowNumber::from(ordinal);
            assert_eq!(
                result_read.cell(row, 1.into()),
                u64::from(ordinal).into(),
                "computed start"
            );
            assert_eq!(
                result_read.cell(row, 2.into()),
                (u64::from(ordinal) + 7).into(),
                "computed end"
            );
        }
    }
    drop((table, store, schema));
    assert_eq!(crate::live_bytes(), 0, "all table storage released");
}

/// Ensure a shared validated slot takes exactly one dictionary snapshot.
fn check_validated_slot_binds_once() {
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let calls = Cell::new(0_usize);
    let make = || {
        calls.set(calls.get() + 1);
        factory::dictionary()
    };
    let validate = |worker: &mut CountingStore, slot: &Rc<LocalTable>, complete: bool| {
        if !complete {
            return Ok(());
        }
        let raw = worker.raw(slot);
        for column in 0..factory::ord(usize::from(raw.width())) {
            match raw.kind(column.into()) {
                CellKind::Symbol => {
                    if usize::from(raw.rows()) > 0
                        && worker.words_bound(slot) == WordBinding::Unbound
                    {
                        worker.bind_words(slot, make());
                    }
                }
                CellKind::Node if usize::from(raw.rows()) > 0 => {
                    let cursor = raw.column(column.into());
                    for row in 0..factory::ord(usize::from(raw.rows())) {
                        let word = cursor.at(row.into());
                        if u64::from(word) >> 32_i32 != 0 {
                            return Err(TableError::UnboundNode { node: word });
                        }
                    }
                }
                CellKind::Node
                | CellKind::Number
                | CellKind::Flag
                | CellKind::Span
                | CellKind::File => {}
            }
        }
        Ok(())
    };
    let symbol = factory::shape(&[CellKind::Symbol]);
    let empty = factory::fill(&mut store, &symbol, &[]).expect("empty");
    validate(&mut store, &empty, true).expect("empty bind");
    let ordinary = factory::fill(
        &mut store,
        &factory::shape(&[CellKind::Number]),
        &[factory::numbers(&[7])],
    )
    .expect("ordinary");
    validate(&mut store, &ordinary, true).expect("nonsymbol");
    let raw_node = (3_u64 << 32_i32) | 7;
    let expected_fault = Err(TableError::UnboundNode {
        node: raw_node.into(),
    });
    let node_first = factory::fill(
        &mut store,
        &factory::shape(&[CellKind::Node, CellKind::Symbol]),
        &[factory::numbers(&[raw_node]), factory::numbers(&[0])],
    )
    .expect("valid dimensions");
    assert_eq!(
        validate(&mut store, &node_first, true),
        expected_fault,
        "fault before symbol"
    );
    let after = factory::fill(
        &mut store,
        &factory::shape(&[CellKind::Symbol, CellKind::Node]),
        &[factory::numbers(&[0]), factory::numbers(&[raw_node])],
    )
    .expect("valid dimensions");
    validate(&mut store, &after, false).expect("partial bind");
    assert_eq!(calls.get(), 0, "no eager snapshot");
    let before = crate::blocks();
    assert_eq!(
        validate(&mut store, &after, true),
        expected_fault,
        "fault after symbol"
    );
    assert!(
        crate::blocks() > before,
        "first dictionary snapshot allocated"
    );
    let clone = Rc::clone(&after);
    let repeat_start = crate::blocks();
    let repeat_live = crate::live_bytes();
    assert_eq!(
        validate(&mut store, &clone, true),
        expected_fault,
        "repeat fault"
    );
    assert_eq!(crate::blocks(), repeat_start, "no repeat snapshot");
    assert_eq!(
        crate::live_bytes(),
        repeat_live,
        "no retained heap growth on repeat fault"
    );
    assert_eq!(calls.get(), 1, "one maker through aliases");
}

ryo_replay::allocation_cases! {
    fn constant_extend_reuses_room() {
        check_constant_extend_reuses_room();
    }

    fn validated_slot_binds_once() {
        check_validated_slot_binds_once();
    }
}
