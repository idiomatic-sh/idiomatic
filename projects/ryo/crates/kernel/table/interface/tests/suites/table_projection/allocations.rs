//! Exercises projection behavior through the table ports.
use crate::support::table_read::fake::LocalTable;
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use crate::{blocks, live_bytes};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _, table::errors::TableError,
    table::types::CellKind, table::types::RowNumber,
    table_columns::interface::TableColumnsServicePort as _,
    table_fill::interface::TableFillServicePort, table_write::interface::TableWriteServicePort,
    worker_tables::interface::WorkerTablesServicePort as _,
};
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn constant_extend_reuses_room() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(constant_extend_reuses_room)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    let table = written(&mut store, &shape(&[CellKind::Number]), 1000);
    for pass in 0_i32..3_i32 {
        let before_live = live_bytes();
        let source = store.read(&table);
        let mut writer = store.write_prefix(&schema, source.width(), source.rows());
        writer.append(
            projection(
                &source,
                (0..ord(usize::from(source.width()))).map(Into::into),
                (0..ord(usize::from(source.rows()))).map(Into::into),
            ),
            source.rows(),
        );
        let before = blocks();
        let mut tail = TableFillServicePort::take(&mut writer);
        tail.resize(1000, 19.into());
        TableWriteServicePort::column(&mut writer, tail);
        if pass != 0_i32 {
            assert_eq!(blocks(), before, "warm constant tail");
        }
        let out = writer.finish();
        store.release(out);
        if pass != 0_i32 {
            assert_eq!(
                live_bytes(),
                before_live,
                "warm constant extend must not retain heap bytes after release"
            );
        }
    }
    for count in [1_000_usize, 4_000] {
        let span_shape = shape(&[CellKind::Span]);
        let mut source = store.write(&span_shape, count.into());
        for ordinal in 0..ord(count) {
            let start = u64::from(ordinal);
            source.row(&[((start << 32_u32) | (start + 7)).into()]);
        }
        let spans = source.finish();
        let output = shape(&[CellKind::Span, CellKind::Number, CellKind::Number]);
        let read = store.read(&spans);
        let mut writer = store.write_prefix(&output, read.width(), read.rows());
        writer.append(
            projection(
                &read,
                (0..ord(usize::from(read.width()))).map(Into::into),
                (0..ord(usize::from(read.rows()))).map(Into::into),
            ),
            read.rows(),
        );
        let cursor = read.column(0.into());
        let start_blocks = blocks();
        let starts = (0..ord(count))
            .map(|row| (u64::from(cursor.at(row.into())) >> 32_u32).into())
            .collect();
        TableWriteServicePort::column(&mut writer, starts);
        assert_eq!(
            blocks() - start_blocks,
            1,
            "one computed start column at {count} rows"
        );
        let end_blocks = blocks();
        let ends = (0..ord(count))
            .map(|row| (u64::from(cursor.at(row.into())) & u64::from(u32::MAX)).into())
            .collect();
        TableWriteServicePort::column(&mut writer, ends);
        assert_eq!(
            blocks() - end_blocks,
            1,
            "one computed end column at {count} rows"
        );
        let result = writer.finish();
        let result_read = store.read(&result);
        for ordinal in 0..ord(count) {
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
}

#[test]
fn validated_slot_binds_once() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(validated_slot_binds_once)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let calls = Cell::new(0_usize);
    let make = || {
        calls.set(calls.get() + 1);
        dictionary()
    };
    let validate = |worker: &mut CountingStore, slot: &Rc<LocalTable>, complete: bool| {
        if !complete {
            return Ok(());
        }
        let raw = worker.raw(slot);
        for column in 0..ord(usize::from(raw.width())) {
            match raw.kind(column.into()) {
                CellKind::Symbol => {
                    if usize::from(raw.rows()) > 0
                        && worker.words_bound(slot) == ryo_table::table::types::WordBinding::Unbound
                    {
                        worker.bind_words(slot, make());
                    }
                }
                CellKind::Node if usize::from(raw.rows()) > 0 => {
                    let cursor = raw.column(column.into());
                    for row in 0..ord(usize::from(raw.rows())) {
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
    let symbol = shape(&[CellKind::Symbol]);
    let empty = fill(&mut store, &symbol, &[]).expect("empty");
    validate(&mut store, &empty, true).expect("empty bind");
    let ordinary =
        fill(&mut store, &shape(&[CellKind::Number]), &[numbers(&[7])]).expect("ordinary");
    validate(&mut store, &ordinary, true).expect("nonsymbol");
    let raw_node = (3_u64 << 32_i32) | 7;
    let node_first = fill(
        &mut store,
        &shape(&[CellKind::Node, CellKind::Symbol]),
        &[numbers(&[raw_node]), numbers(&[0])],
    )
    .expect("valid dimensions");
    assert_eq!(
        validate(&mut store, &node_first, true),
        Err(TableError::UnboundNode {
            node: raw_node.into()
        }),
        "fault before symbol"
    );
    let after = fill(
        &mut store,
        &shape(&[CellKind::Symbol, CellKind::Node]),
        &[numbers(&[0]), numbers(&[raw_node])],
    )
    .expect("valid dimensions");
    validate(&mut store, &after, false).expect("partial bind");
    assert_eq!(calls.get(), 0, "no eager snapshot");
    let before = blocks();
    assert_eq!(
        validate(&mut store, &after, true),
        Err(TableError::UnboundNode {
            node: raw_node.into()
        }),
        "fault after symbol"
    );
    assert!(blocks() > before, "first dictionary snapshot allocated");
    let clone = Rc::clone(&after);
    let repeat_start = blocks();
    let repeat_live = live_bytes();
    assert_eq!(
        validate(&mut store, &clone, true),
        Err(TableError::UnboundNode {
            node: raw_node.into()
        }),
        "repeat fault"
    );
    assert_eq!(blocks(), repeat_start, "no repeat snapshot");
    assert_eq!(
        live_bytes(),
        repeat_live,
        "no retained heap growth on repeat fault"
    );
    assert_eq!(calls.get(), 1, "one maker through aliases");
}
