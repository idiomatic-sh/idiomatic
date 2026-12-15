//! table contract checks.
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::{
    table::types::CellKind, table::types::FileRenumbering, table::types::Half,
    table::types::WordRenumbering, worker_tables::interface::WorkerTablesServicePort as _,
};

/// Remap only identifier-bearing words on receipt.
#[test]
fn renumber_maps_file_and_symbol_cells() {
    let mut store = CountingStore::default();
    let schema = shape(&[
        CellKind::File,
        CellKind::Node,
        CellKind::Symbol,
        CellKind::Span,
        CellKind::Number,
        CellKind::Flag,
    ]);
    let table = rows(
        &mut store,
        &schema,
        &[&[0, 8, 1, 123, 83, 1], &[u64::MAX; 6]],
    );
    let packed = store
        .pack(
            &table,
            2.into(),
            vec![
                ryo_table::table::types::PackedColumn::Translated(numbers(&[2, u64::MAX])),
                ryo_table::table::types::PackedColumn::Translated(numbers(&[
                    (2_u64 << 32_i32) | 8,
                    u64::MAX,
                ])),
                ryo_table::table::types::PackedColumn::Translated(numbers(&[5, u64::MAX])),
                ryo_table::table::types::PackedColumn::Original,
                ryo_table::table::types::PackedColumn::Original,
                ryo_table::table::types::PackedColumn::Original,
            ],
        )
        .expect("pack");
    let got = store.renumber(
        packed,
        FileRenumbering(&[0, 0, 7].map(Half::from)),
        WordRenumbering(&[0, 0, 0, 0, 0, 11].map(Half::from)),
    );
    assert_rows(
        &store.packed(&got),
        &[&[7, (7_u64 << 32_i32) | 8, 11, 123, 83, 1], &[u64::MAX; 6]],
    );
    let pop = store.population(&schema, &[&got]).expect("consistent");
    assert_eq!(
        store
            .pieces(&pop, 1.into(), (7_u64 << 32_i32).into())
            .count(),
        1,
        "block home remapped"
    );
    let empty = written(&mut store, &schema, 0);
    let empty_packed = store
        .pack(
            &empty,
            3.into(),
            std::iter::repeat_with(|| ryo_table::table::types::PackedColumn::Original).take(6),
        )
        .expect("empty carry");
    let empty_block = store.renumber(empty_packed, FileRenumbering(&[]), WordRenumbering(&[]));
    let empty_population = store
        .population(&schema, &[&empty_block])
        .expect("empty block");
    assert_eq!(
        store.pieces(&empty_population, 1.into(), 0.into()).count(),
        1,
        "empty block home is zero"
    );
}
