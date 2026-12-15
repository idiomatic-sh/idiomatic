//! Public table interface integration tests through the worker factory.
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _, table::types::CellWord,
    table::types::RowNumber,
};

use crate::support::store_factory::fake::Factory;
use crate::support::tables::builder::{shape, written};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _, table::types::CellKind,
    table_read::interface::TableReadServicePort as _, tables::interface::TablesServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as _,
};

#[test]
fn a_worker_store_reads_the_cells_of_its_first_table() {
    let mut store = Factory.worker(ryo_table::tables::types::WorkerShare(1.into()));
    let schema = shape(&[CellKind::Number]);
    let table = written(&mut store, &schema, 2);
    let view = store.read(&table);
    assert_eq!(usize::from(view.rows()), 2);
    assert_eq!(u64::from(view.cell(1.into(), 0.into())), 1);
}

#[test]
fn bound_symbol_lookup_preserves_provider_words_and_adopted_storage() {
    use crate::support::tables::builder::{assert_rows, dictionary, fill, numbers};

    let mut store = Factory.worker(ryo_table::tables::types::WorkerShare(1.into()));
    let schema = shape(&[CellKind::Symbol]);
    let raw = fill(&mut store, &schema, &[numbers(&[0, 3, 0])]).expect("valid provider");
    let storage = raw.payload(0);
    let provider = store.raw(&raw);
    assert_rows(&provider, &[&[0], &[3], &[0]]);
    store.bind_words(&raw, dictionary());
    let bound = store.bound(&raw);
    assert!(!bound.translated(0));
    assert_eq!(bound.payload(0), storage);
    assert_rows(&provider, &[&[0], &[3], &[0]]);
    let before = store.snapshot();
    let reader = store.read(&bound);
    assert_rows(&reader, &[&[11], &[77], &[11]]);
    assert_eq!(store.snapshot()[0] - before[0], 3);
    assert_eq!(
        reader.rows_of(0.into(), 11.into()).0,
        [0, 2].map(RowNumber::from)
    );
    assert_eq!(reader.rows_of(0.into(), 0.into()).0, []);
    assert_eq!(
        reader.find(0.into(), 77.into()).collect::<Vec<_>>(),
        [RowNumber::from(1)]
    );
}

#[test]
fn raw_extent_columns_open_once_and_stop_at_the_first_fault() {
    use crate::support::tables::builder::{fill, numbers, ord};
    use ryo_table::{
        table::schema::ColumnNumber, table_columns::interface::TableColumnsServicePort,
    };
    use std::sync::atomic::Ordering;

    // The extent policy belongs to execute. This checks the original words and the
    // cost of its catalog-order, first-fault traversal through the table interface.
    fn first_mismatch(
        raw: &impl TableColumnsServicePort,
        expected: &[(CellKind, CellWord)],
    ) -> Option<(ColumnNumber, RowNumber)> {
        for (index, &(kind, word)) in expected.iter().enumerate() {
            let column = ord(index).into();
            assert_eq!(raw.kind(column), kind);
            let cursor = raw.column(column);
            for position in 0..ord(usize::from(raw.rows())) {
                let row = position.into();
                if cursor.at(row) != word {
                    return Some((column, row));
                }
            }
        }
        None
    }

    let mut store = Factory.worker(ryo_table::tables::types::WorkerShare(1.into()));
    let schema = shape(&[CellKind::Node, CellKind::Span, CellKind::File]);
    let node = 0x0000_0009_0000_000b_u64;
    let span = 0x0000_0003_0000_0005_u64;
    let expected = [
        (CellKind::Node, node.into()),
        (CellKind::Span, span.into()),
        (CellKind::File, 9.into()),
    ];
    for (middle, fault, columns, reads) in [
        ([span; 3], None, 3, 9),
        ([span, 0, span], Some((1.into(), 1.into())), 2, 5),
    ] {
        let slot = fill(
            &mut store,
            &schema,
            &[numbers(&[node; 3]), numbers(&middle), numbers(&[9; 3])],
        )
        .expect("valid provider shape");
        let before = store.snapshot();
        let opened = slot.counters.raw_columns.load(Ordering::Relaxed);
        assert_eq!(first_mismatch(&store.raw(&slot), &expected), fault);
        assert_eq!(
            slot.counters.raw_columns.load(Ordering::Relaxed) - opened,
            columns
        );
        let after = store.snapshot();
        assert_eq!(after[0] - before[0], 0, "no scalar reader calls");
        assert_eq!(
            after[1] - before[1],
            reads,
            "one cursor call per visited word"
        );
    }
}

#[test]
fn renumbered_file_pieces_are_read_through_the_receiving_worker() {
    use crate::support::tables::builder::{assert_rows, piece};
    use ryo_table::{
        table::types::FileRenumbering, table::types::Half, table::types::KeyReach,
        table::types::PopulationEquality, table::types::WordRenumbering,
    };

    let mut sender = Factory.worker(ryo_table::tables::types::WorkerShare(1.into()));
    let mut receiver = Factory.worker(ryo_table::tables::types::WorkerShare(1.into()));
    let schema = shape(&[CellKind::File, CellKind::Number]);
    let sent = piece(&mut sender, &schema, 2, &[&[2, 37]]);
    let files = [0, 1, 9].map(Half::from);
    let renumbered = receiver.renumber(sent, FileRenumbering(&files), WordRenumbering(&[]));
    let table = receiver
        .population(&schema, &[&renumbered])
        .expect("one compatible piece");
    assert_rows(&receiver.read(&table), &[&[9, 37]]);
    assert_eq!(receiver.same_rows(&table, &table), PopulationEquality::Same);
    assert_eq!(receiver.reach(&table, 1.into()), KeyReach::EveryPiece);
}
