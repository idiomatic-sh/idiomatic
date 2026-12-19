//! Exercises population behavior through the table ports.
use crate::support::tables::factory::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _, table::types::CellKind,
    table::types::KeyReach, table::types::PopulationEquality,
    worker_tables::interface::WorkerTablesServicePort as _,
};

#[test]
fn a_key_reads_only_its_files_pieces() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Node, CellKind::Number]);
    let first = piece(&mut store, &schema, 2, &[&[1, 11]]);
    let second = piece(&mut store, &schema, 3, &[&[2, 22]]);
    let column = piece(&mut store, &schema, 2, &[&[3, 33]]);
    let pop = store
        .population(&schema, &[&first, &second, &column])
        .expect("three pieces");
    let markers = |col, key| {
        store
            .pieces(&pop, col, key)
            .map(|reader| u64::from(reader.cell(0.into(), 1.into())))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        store.reach(&pop, 0.into()),
        KeyReach::FilePieces,
        "node file reach"
    );
    assert_eq!(
        markers(0.into(), (2_u64 << 32_i32).into()),
        [11, 33],
        "ordered homes"
    );
    assert!(
        markers(0.into(), (8_u64 << 32_i32).into()).is_empty(),
        "missing home"
    );
    assert_eq!(
        markers(0.into(), u64::MAX.into()),
        [11, 22, 33],
        "absent reads all"
    );
    assert_eq!(markers(1.into(), 8.into()), [11, 22, 33], "every piece");
    let empty = store.population(&schema, &[]).expect("empty population");
    assert_eq!(
        store.pieces(&empty, 0.into(), 0.into()).count(),
        0,
        "zero pieces"
    );
    let local = written(&mut store, &schema, 1);
    assert_eq!(
        store.pieces(&local, 0.into(), 0.into()).count(),
        1,
        "ordinary table"
    );
}

#[test]
fn population_equality_compares_piece_content() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let first = piece(&mut store, &schema, 0, &[&[4], &[9]]);
    let pop = store.population(&schema, &[&first]).expect("population");
    for (home, rows, expected) in [
        (0, &[&[4][..], &[9]][..], PopulationEquality::Same),
        (1, &[&[4][..], &[9]], PopulationEquality::Different),
        (0, &[&[5][..], &[9]], PopulationEquality::Different),
        (0, &[&[4][..]], PopulationEquality::Different),
    ] {
        let second = piece(&mut store, &schema, home, rows);
        let other = store.population(&schema, &[&second]).expect("population");
        assert_eq!(store.same_rows(&pop, &other), expected, "home and content");
    }
    let leading = piece(&mut store, &schema, 0, &[&[4]]);
    let trailing = piece(&mut store, &schema, 0, &[&[9]]);
    let split = store
        .population(&schema, &[&leading, &trailing])
        .expect("split");
    assert_eq!(
        store.same_rows(&pop, &split),
        PopulationEquality::Different,
        "piece boundaries"
    );
    let empty = store.population(&schema, &[]).expect("empty");
    let zero = piece(&mut store, &schema, 0, &[]);
    let declared = store
        .population(&schema, &[&zero])
        .expect("empty with provider");
    assert_eq!(
        store.same_rows(&empty, &declared),
        PopulationEquality::Different,
        "schema presence"
    );
}
