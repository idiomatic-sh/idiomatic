//! Behavioral proofs of `population::service` assembly, routing, equality, and materialization.

use super::service::{PopulationService, reach, same_population};
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use crate::tables::concepts::stores::types::Stores;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, FileRenumbering, Half, KeyReach, PackTables as _,
    PackedColumn, PopulationEquality, RowCount, RowNumber, StoreFactory as _, TableWrite as _,
    Tables as _, WordRenumbering, WorkerShare,
};
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn assemble_routes_local_file_pieces_and_compares_equality() {
    let room = Rc::new(WorkerRoom::default());
    let service = PopulationService::new(
        Rc::new(RoomService::new(Rc::clone(&room), Off)),
        Rc::new(IndexService::new(room, Off)),
    );
    let decl = test_shape(&[("file", CellKind::File)]);
    let p1 = PackedTable::from_parts(
        decl.clone(),
        RowCount::from(2),
        HomeFile(1),
        Arc::from([Arc::new(StoredWords::standalone(Words::Constant(
            CellWord::from(1_u64),
        )))]),
    );
    let p2 = PackedTable::from_parts(
        decl.clone(),
        RowCount::from(1),
        HomeFile(2),
        Arc::from([Arc::new(StoredWords::standalone(Words::Constant(
            CellWord::from(2_u64),
        )))]),
    );
    let pop = match service.assemble(&decl, &[&p1, &p2]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("assemble failed: {error:?}"),
    };
    assert_eq!(pop.rows, RowCount::from(3));
    assert_eq!(reach(&pop, ColumnNumber::from(0_u32)), KeyReach::FilePieces);
    let mut rows = Vec::new();
    service.matching_rows(
        &pop,
        ColumnNumber::from(0_u32),
        CellWord::from(2_u64),
        &mut rows,
    );
    assert_eq!(rows, vec![RowNumber::from(2_u32)]);
    let full = service.materialize(&pop);
    assert_eq!(full.rows, RowCount::from(3));
    let pop2 = match service.assemble(&decl, &[&p1, &p2]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("assemble 2 failed: {error:?}"),
    };
    assert_eq!(same_population(&pop, &pop2), PopulationEquality::Same);

    // Two empty populations with different prepared shapes compare as Same.
    let other_decl = test_shape(&[("other", CellKind::Number)]);
    let empty_a = match service.assemble(&decl, &[]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("empty_a failed: {error:?}"),
    };
    let empty_b = match service.assemble(&other_decl, &[]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("empty_b failed: {error:?}"),
    };
    assert_eq!(
        same_population(&empty_a, &empty_b),
        PopulationEquality::Same
    );
}

/// Builds a packed `(file, span, num)` fixture with non-constant Span and Full-width Number columns.
fn build_words_id_fixture(
    store: &mut crate::tables::concepts::store::types::Store<ColumnPoolService<Off>, Off>,
    prepared: &crate::tables::concepts::prepared_shape::types::PreparedShape,
) -> PackedTable {
    let mut writer = store.write(prepared, RowCount::from(4));
    for (span, num) in [
        (100_u64, 1_u64 << 42_u32),
        (420_u64, 7_u64),
        (210_u64, 99_u64),
        (900_u64, 1_u64 << 43_u32),
    ] {
        writer.row(&[
            CellWord::from(1_u64),
            CellWord::from(span),
            CellWord::from(num),
        ]);
    }
    let table = writer.finish();
    match store.pack(
        &table,
        CellWord::from(1_u64),
        [
            PackedColumn::Original,
            PackedColumn::Original,
            PackedColumn::Original,
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack original failed: {error:?}"),
    }
}

#[test]
fn same_rows_reuses_shared_words_id_across_renumber_and_repack() {
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
        ("file", CellKind::File),
        ("span", CellKind::Span),
        ("num", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);
    let packed_orig = build_words_id_fixture(&mut store, &prepared);
    let pop_orig = match store.population(&prepared, &[&packed_orig]) {
        Ok(pop) => pop,
        Err(error) => panic!("population orig failed: {error:?}"),
    };

    // Repacking a single-piece population with Original preserves every column's WordsId under a new PackedId.
    let packed_repacked = match store.pack(
        &pop_orig,
        CellWord::from(1_u64),
        [
            PackedColumn::Original,
            PackedColumn::Original,
            PackedColumn::Original,
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("repack failed: {error:?}"),
    };
    assert_ne!(packed_orig.id(), packed_repacked.id());
    for col in 0..3 {
        assert_eq!(
            packed_orig.columns()[col].id,
            packed_repacked.columns()[col].id
        );
    }
    let pop_repacked = match store.population(&prepared, &[&packed_repacked]) {
        Ok(pop) => pop,
        Err(error) => panic!("population repacked failed: {error:?}"),
    };
    assert_eq!(
        store.same_rows(&pop_orig, &pop_repacked),
        PopulationEquality::Same
    );

    // Identity-renumbering mints a new PackedId while sharing untouched Span/Number WordsIds.
    let orig_span_id = packed_orig.columns()[1].id;
    let orig_num_id = packed_orig.columns()[2].id;
    let orig_packed_id = packed_orig.id();
    let file_map = [Half::from(0), Half::from(1)];
    let packed_renumbered = store.renumber(
        packed_orig,
        FileRenumbering(&file_map),
        WordRenumbering(&[]),
    );
    assert_ne!(orig_packed_id, packed_renumbered.id());
    assert_eq!(packed_renumbered.columns()[1].id, orig_span_id);
    assert_eq!(packed_renumbered.columns()[2].id, orig_num_id);
    let pop_renumbered = match store.population(&prepared, &[&packed_renumbered]) {
        Ok(pop) => pop,
        Err(error) => panic!("population renumbered failed: {error:?}"),
    };
    assert_eq!(
        store.same_rows(&pop_orig, &pop_renumbered),
        PopulationEquality::Same
    );

    // Replacing one column while sharing the others keeps shared WordsIds yet reports Different.
    let packed_diff = match store.pack(
        &pop_orig,
        CellWord::from(1_u64),
        [
            PackedColumn::Original,
            PackedColumn::Original,
            PackedColumn::Translated(vec![
                CellWord::from(1_u64 << 42_u32),
                CellWord::from(8_u64),
                CellWord::from(99_u64),
                CellWord::from(1_u64 << 43_u32),
            ]),
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack diff failed: {error:?}"),
    };
    assert_eq!(packed_diff.columns()[1].id, orig_span_id);
    assert_ne!(packed_diff.columns()[2].id, orig_num_id);
    let pop_diff = match store.population(&prepared, &[&packed_diff]) {
        Ok(pop) => pop,
        Err(error) => panic!("population diff failed: {error:?}"),
    };
    assert_eq!(
        store.same_rows(&pop_orig, &pop_diff),
        PopulationEquality::Different
    );
}
