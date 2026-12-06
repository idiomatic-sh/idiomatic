//! A worker can copy a column cursor while it keeps its underlying cells borrowed.
use crate::{CellWord, ColumnRead, RowNumber};

#[derive(Clone, Copy)]
struct Cursor<'a>(&'a [CellWord]);

impl ColumnRead for Cursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).expect("fixture ordinal")]
    }
}

#[test]
fn table_ports_compose_on_one_worker() {
    let cells = [57, 83].map(CellWord::from);
    let cursor = Cursor(&cells);
    let copy = cursor;
    assert_eq!(copy.at(1.into()), cells[1]);
    assert_eq!(cursor.at(0.into()), cells[0]);
}

mod support {
    include!("../../tests/support/mod.rs");
}

use crate::{CellKind, StoreFactory as _, StoredRead as _, TableRead as _, Tables as _};
use support::store_factory::fake::Factory;
use support::tables::builder::{shape, written};

#[test]
fn a_worker_store_reads_the_cells_of_its_first_table() {
    let mut store = Factory.worker(crate::WorkerShare(1.into()));
    let schema = shape(&[CellKind::Number]);
    let table = written(&mut store, &schema, 2);
    let view = store.read(&table);
    assert_eq!(usize::from(view.rows()), 2);
    assert_eq!(u64::from(view.cell(1.into(), 0.into())), 1);
}

#[test]
fn bound_symbol_lookup_preserves_provider_words_and_adopted_storage() {
    use support::tables::builder::{assert_rows, dictionary, fill, numbers};

    let mut store = Factory.worker(crate::WorkerShare(1.into()));
    let schema = shape(&[CellKind::Symbol]);
    let raw = fill(&mut store, &schema, &[numbers(&[0, 3, 0])]).expect("valid provider");
    let storage = raw.payload(0);
    store.bind_words(&raw, dictionary);
    let bound = store.bound(&raw);
    assert!(!bound.translated(0));
    assert_eq!(bound.payload(0), storage);
    assert_rows(&store.raw(&raw), &[&[0], &[3], &[0]]);
    let before = store.snapshot();
    let reader = store.read(&bound);
    assert_rows(&reader, &[&[11], &[77], &[11]]);
    assert_eq!(store.snapshot()[0] - before[0], 3);
    assert_eq!(
        reader.find(0.into(), 77.into(), |row| {
            if row == 1.into() {
                crate::RowHit::Hit
            } else {
                crate::RowHit::Miss
            }
        }),
        crate::RowHit::Hit
    );
}

#[test]
fn renumbered_file_pieces_are_read_through_the_receiving_worker() {
    use crate::{FileRenumbering, Half, KeyReach, PopulationEquality, WordRenumbering};
    use support::tables::builder::{assert_rows, piece};

    let mut sender = Factory.worker(crate::WorkerShare(1.into()));
    let mut receiver = Factory.worker(crate::WorkerShare(1.into()));
    let schema = shape(&[CellKind::File, CellKind::Number]);
    let sent = piece(&mut sender, &schema, 0, &[&[0, 37]]);
    let files = [0, 1, 9].map(Half::from);
    let renumbered = receiver.renumber(sent, FileRenumbering(&files), WordRenumbering(&[]));
    let table = receiver
        .population(&schema, &[&renumbered])
        .expect("one compatible piece");
    assert_rows(&receiver.read(&table), &[&[9, 37]]);
    assert_eq!(receiver.same_rows(&table, &table), PopulationEquality::Same);
    assert_eq!(receiver.reach(&table, 1.into()), KeyReach::EveryPiece);
}
