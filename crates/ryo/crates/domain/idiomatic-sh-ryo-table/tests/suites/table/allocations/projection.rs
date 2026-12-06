//! Exercises projection behavior through the table ports.
use crate::blocks;
use crate::support::table_read::fake::LocalTable;
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{
    CellKind, ColumnRead as _, RowNumber, StoredRead as _, TableError, TableFill, TableRead as _,
    TableWrite, Tables as _,
};
use std::cell::Cell;
use std::rc::Rc;

pub(super) fn constant_extend_reuses_room() {
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    let table = written(&mut store, &shape(&[CellKind::Number]), 1000);
    for pass in 0_i32..3_i32 {
        let mut writer = store.write_prefix(&schema, 1000.into(), 1.into());
        writer.append(&store.read(&table));
        let before = blocks();
        let mut tail = TableFill::take(&mut writer);
        tail.resize(1000, 19.into());
        TableWrite::column(&mut writer, tail);
        if pass != 0_i32 {
            assert_eq!(blocks(), before, "warm constant tail");
        }
        let out = writer.finish();
        store.release(out);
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
        let mut writer = store.write_prefix(&output, count.into(), 1.into());
        let read = store.read(&spans);
        writer.append(&read);
        let cursor = read.column(0.into());
        let start_blocks = blocks();
        let starts = (0..ord(count))
            .map(|row| (u64::from(cursor.at(row.into())) >> 32_u32).into())
            .collect();
        TableWrite::column(&mut writer, starts);
        assert_eq!(
            blocks() - start_blocks,
            1,
            "one computed start column at {count} rows"
        );
        let end_blocks = blocks();
        let ends = (0..ord(count))
            .map(|row| (u64::from(cursor.at(row.into())) & u64::from(u32::MAX)).into())
            .collect();
        TableWrite::column(&mut writer, ends);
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

pub(super) fn validated_slot_binds_once() {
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
        for column in 0..ord(usize::from(worker.raw(slot).width())) {
            let raw = worker.raw(slot);
            match raw.kind(column.into()) {
                CellKind::Symbol => worker.bind_words(slot, make),
                CellKind::Node if usize::from(raw.rows()) > 0 => {
                    let word = raw.cell(0.into(), column.into());
                    if u64::from(word) >> 32_i32 != 0 {
                        return Err(TableError::UnboundNode { node: word });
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
    assert_eq!(
        validate(&mut store, &clone, true),
        Err(TableError::UnboundNode {
            node: raw_node.into()
        }),
        "repeat fault"
    );
    assert_eq!(blocks(), repeat_start, "no repeat snapshot");
    assert_eq!(calls.get(), 1, "one maker through aliases");
}
