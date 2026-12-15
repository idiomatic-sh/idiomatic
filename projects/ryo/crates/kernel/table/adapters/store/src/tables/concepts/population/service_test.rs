//! Behavioral proofs of `population::service` assembly, routing, equality, and materialization.

use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::Half;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::PopulationEquality;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordRenumbering;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn assemble_routes_local_file_pieces_and_compares_equality() {
    let room = Rc::new(WorkerRoom::default());
    let service = super::factory::new(
        Rc::new(crate::tables::concepts::worker_room::factory::new(
            Rc::clone(&room),
            Off,
        )),
        Rc::new(crate::tables::types_test::indexes()),
        Off,
    );
    check(&service);
}
fn check(service: &impl super::interface::PopulationServicePort) {
    use super::types::{PieceIndex, PieceSelection};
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
    assert_eq!(
        service.reach(&pop, ColumnNumber::from(0_u32)),
        KeyReach::FilePieces
    );
    assert_eq!(
        service
            .assemble(&decl, &[&p1, &p2])
            .map(|assembled| assembled.rows),
        Ok(RowCount::from(3))
    );
    let wrong = test_shape(&[("y", CellKind::Number)]);
    assert_eq!(
        service
            .assemble(&wrong, &[&p1])
            .map(|assembled| assembled.rows),
        Err(ryo_table::table::errors::TableError::ShapesDiffer)
    );
    assert_eq!(
        service.piece_offsets(&pop),
        &[RowNumber::from(0), RowNumber::from(2)]
    );
    assert_eq!(
        service.matching_piece_indices(&pop, 0.into(), 2_u64.into()),
        PieceSelection::One(PieceIndex(1))
    );
    assert_eq!(
        service
            .find_in_population(&pop, 0.into(), 1_u64.into())
            .collect::<Vec<_>>(),
        vec![RowNumber::from(0), RowNumber::from(1)]
    );
    let mut rows = Vec::new();
    let expected = vec![RowNumber::from(2_u32)];
    assert_ne!(rows, expected);
    service.matching_rows(
        &pop,
        ColumnNumber::from(0_u32),
        CellWord::from(2_u64),
        &mut rows,
    );
    assert_eq!(rows, expected);
    assert_eq!(service.materialize(&pop).rows, RowCount::from(3));
    let pop2 = match service.assemble(&decl, &[&p1, &p2]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("assemble 2 failed: {error:?}"),
    };
    assert_eq!(
        service.same_population(&pop, &pop2),
        PopulationEquality::Same
    );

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
        service.same_population(&empty_a, &empty_b),
        PopulationEquality::Same
    );
}

/// Builds a packed `(file, span, num)` fixture with non-constant Span and Full-width Number columns.
fn build_words_id_fixture(
    store: &mut impl ryo_table::worker_tables::interface::WorkerTablesServicePort<
        Packed = PackedTable,
        Prepared = crate::tables::concepts::prepared_shape::types::PreparedShape,
    >,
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
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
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
    assert_ne!(packed_orig.id, packed_repacked.id);
    for col in 0..3 {
        assert_eq!(packed_orig.columns[col].id, packed_repacked.columns[col].id);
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
    assert!(packed_orig.columns.len() >= 3, "all three columns survive");
    let orig_span_id = packed_orig.columns[1].id;
    let orig_num_id = packed_orig.columns[2].id;
    let orig_packed_id = packed_orig.id;
    let file_map = [Half::from(0), Half::from(1)];
    let packed_renumbered = store.renumber(
        packed_orig,
        FileRenumbering(&file_map),
        WordRenumbering(&[]),
    );
    assert_ne!(orig_packed_id, packed_renumbered.id);
    assert!(
        packed_renumbered.columns.len() >= 3,
        "all three columns survive"
    );
    assert_eq!(packed_renumbered.columns[1].id, orig_span_id);
    assert_eq!(packed_renumbered.columns[2].id, orig_num_id);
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
    assert!(packed_diff.columns.len() >= 3, "all three columns survive");
    assert_eq!(packed_diff.columns[1].id, orig_span_id);
    assert_ne!(packed_diff.columns[2].id, orig_num_id);
    let pop_diff = match store.population(&prepared, &[&packed_diff]) {
        Ok(pop) => pop,
        Err(error) => panic!("population diff failed: {error:?}"),
    };
    assert_eq!(
        store.same_rows(&pop_orig, &pop_diff),
        PopulationEquality::Different
    );
}

/// Local instruments counter tracking `StorePoint::PopulationFull` enters.
#[derive(Clone, Default)]
struct FullPopCounter(Arc<std::sync::atomic::AtomicUsize>);

impl instrumentation::Instruments for FullPopCounter {
    type Start = ();
    fn enter(&self, point: instrumentation::PointName) -> Self::Start {
        if point == crate::tables::types::StorePoint::PopulationFull.into() {
            assert!(
                std::path::Path::new(std::panic::Location::caller().file())
                    .ends_with("population/service.rs"),
                "the materialization clock must originate at the population owner"
            );
            let _prev = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    fn leave(&self, _start: Self::Start, _counts: &[instrumentation::MeasurementCount]) {}
    fn outcome(&self, _point: instrumentation::PointName, _outcome: instrumentation::OutcomeName) {}
}

/// Packs two multi-encoding pieces for zero-materialization population cursor tests.
fn pack_mixed_pieces(
    store: &mut impl ryo_table::worker_tables::interface::WorkerTablesServicePort<
        Packed = PackedTable,
        Prepared = crate::tables::concepts::prepared_shape::types::PreparedShape,
    >,
    prepared: &crate::tables::concepts::prepared_shape::types::PreparedShape,
) -> (PackedTable, PackedTable) {
    let mut w1 = store.write(prepared, RowCount::from(3));
    for idx in 0_u64..3 {
        w1.row(&[
            CellWord::from(1_u64),
            CellWord::from((1_u64 << 32_u32) + 10 + idx),
            CellWord::from(100 + idx),
            CellWord::from(500 + idx * 7),
        ]);
    }
    let t1 = w1.finish();
    let p1 = store
        .pack(
            &t1,
            CellWord::from(1_u64),
            [
                PackedColumn::Original,
                PackedColumn::Original,
                PackedColumn::Original,
                PackedColumn::Original,
            ],
        )
        .expect("pack p1");
    let mut w2 = store.write(prepared, RowCount::from(2));
    w2.row(&[
        CellWord::from(2_u64),
        CellWord::from((2_u64 << 32_u32) + 5),
        CellWord::from(1_u64 << 45_u32),
        CellWord::from(u64::MAX),
    ]);
    w2.row(&[
        CellWord::from(2_u64),
        CellWord::from((2_u64 << 32_u32) + 9),
        CellWord::from(7_u64),
        CellWord::from(99_999_u64),
    ]);
    let t2 = w2.finish();
    let p2 = store
        .pack(
            &t2,
            CellWord::from(2_u64),
            [
                PackedColumn::Original,
                PackedColumn::Original,
                PackedColumn::Original,
                PackedColumn::Original,
            ],
        )
        .expect("pack p2");
    store.release(t1);
    store.release(t2);
    (p1, p2)
}

#[test]
fn population_empty_and_single_piece_decode_without_materializing() {
    use std::sync::atomic::Ordering;

    let kit = FullPopCounter::default();
    let stores = crate::tables::types_test::stores(
        crate::tables::types_test::pool::new(kit.clone()),
        kit.clone(),
    );
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
        ("file", CellKind::File),
        ("node", CellKind::Node),
        ("seq", CellKind::Number),
        ("val", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);

    let empty_pop = store.population(&prepared, &[]).expect("empty pop");
    let empty_reader = store.read(&empty_pop);
    let empty_col = empty_reader.column(ColumnNumber::from(0));
    assert!(matches!(
        empty_col.direct_slice(),
        ryo_table::table::types::DirectSlice::Translated
    ));
    assert_eq!(empty_col.at(RowNumber::from(0)), CellWord::from(u64::MAX));
    assert_eq!(
        empty_reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(u64::MAX)
    );

    let (p1, _p2) = pack_mixed_pieces(&mut store, &prepared);
    let one_pop = store.population(&prepared, &[&p1]).expect("one pop");
    let one_reader = store.read(&one_pop);
    let one_col_const = one_reader.column(ColumnNumber::from(0));
    let one_col_seq = one_reader.column(ColumnNumber::from(2));
    assert!(matches!(
        one_col_const.direct_slice(),
        ryo_table::table::types::DirectSlice::Translated
    ));
    assert_eq!(one_col_const.at(RowNumber::from(0)), CellWord::from(1_u64));
    assert_eq!(
        one_col_const.at(RowNumber::from(3)),
        CellWord::from(u64::MAX),
        "out-of-bounds column().at() on Constant 1-piece population must return NULL_WORD"
    );
    assert_eq!(one_col_seq.at(RowNumber::from(2)), CellWord::from(102_u64));
    assert_eq!(
        one_col_seq.at(RowNumber::from(3)),
        CellWord::from(u64::MAX),
        "out-of-bounds column().at() on Sequence 1-piece population must return NULL_WORD"
    );
    assert_eq!(
        one_reader.cell(RowNumber::from(2), ColumnNumber::from(2)),
        CellWord::from(102_u64)
    );
    assert_eq!(
        one_reader.cell(RowNumber::from(3), ColumnNumber::from(0)),
        CellWord::from(u64::MAX),
        "out-of-bounds cell on Constant 1-piece population must return NULL_WORD"
    );
    assert_eq!(kit.0.load(Ordering::Relaxed), 0);
    store.release(empty_pop);
    store.release(one_pop);
}

#[test]
fn population_multi_piece_column_cell_and_file_pieces_do_not_materialize() {
    use std::sync::atomic::Ordering;

    let kit = FullPopCounter::default();
    let stores = crate::tables::types_test::stores(
        crate::tables::types_test::pool::new(kit.clone()),
        kit.clone(),
    );
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
        ("file", CellKind::File),
        ("node", CellKind::Node),
        ("seq", CellKind::Number),
        ("val", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);
    let (p1, p2) = pack_mixed_pieces(&mut store, &prepared);
    let multi = store.population(&prepared, &[&p1, &p2]).expect("multi pop");
    assert_eq!(
        store.reach(&multi, ColumnNumber::from(0)),
        KeyReach::FilePieces
    );
    assert_eq!(
        store.reach(&multi, ColumnNumber::from(1)),
        KeyReach::FilePieces
    );
    assert_eq!(
        store.reach(&multi, ColumnNumber::from(2)),
        KeyReach::EveryPiece
    );

    let reader = store.read(&multi);
    let cols: Vec<_> = (0_u32..4)
        .map(|col| reader.column(ColumnNumber::from(col)))
        .collect();
    for col in &cols {
        assert!(matches!(
            col.direct_slice(),
            ryo_table::table::types::DirectSlice::Translated
        ));
    }
    let expected: [[u64; 4]; 5] = [
        [1, (1 << 32) + 10, 100, 500],
        [1, (1 << 32) + 11, 101, 507],
        [1, (1 << 32) + 12, 102, 514],
        [2, (2 << 32) + 5, 1 << 45, u64::MAX],
        [2, (2 << 32) + 9, 7, 99_999],
    ];
    for (row_idx, want_row) in expected.iter().enumerate() {
        let row = RowNumber::from(u32::try_from(row_idx).expect("fits u32"));
        for (col_idx, &want) in want_row.iter().enumerate() {
            let col = ColumnNumber::from(u32::try_from(col_idx).expect("fits u32"));
            assert_eq!(cols[col_idx].at(row), CellWord::from(want));
            assert_eq!(reader.cell(row, col), CellWord::from(want));
        }
    }
    assert_eq!(cols[0].at(RowNumber::from(5)), CellWord::from(u64::MAX));
    assert_eq!(cols[2].at(RowNumber::from(5)), CellWord::from(u64::MAX));
    assert_eq!(
        reader.cell(RowNumber::from(5), ColumnNumber::from(0)),
        CellWord::from(u64::MAX)
    );
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(9)),
        CellWord::from(u64::MAX)
    );
    assert!(matches!(
        reader.column(ColumnNumber::from(9)).direct_slice(),
        ryo_table::table::types::DirectSlice::Translated
    ));

    let mut matched = Vec::new();
    reader.matching(
        ColumnNumber::from(1),
        CellWord::from((2_u64 << 32_u32) + 9),
        &mut matched,
    );
    assert_eq!(matched, vec![RowNumber::from(4)]);
    let seen = reader.find(0.into(), 2.into()).next();
    assert_eq!(seen, Some(RowNumber::from(3)));
    assert_eq!(
        kit.0.load(Ordering::Relaxed),
        0,
        "column(), cell(), and FilePieces matching()/find() must never trigger PopulationFull"
    );
    drop(cols);
    store.release(multi);
}

#[test]
fn repeated_multi_piece_lookups_materialize_once_in_population_owner() {
    use ryo_table::table_read::interface::TableReadServicePort as _;
    let kit = FullPopCounter::default();
    let mut store = crate::tables::types_test::stores(
        crate::tables::types_test::pool::new(kit.clone()),
        kit.clone(),
    )
    .worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
        ("file", CellKind::File),
        ("node", CellKind::Node),
        ("seq", CellKind::Number),
        ("val", CellKind::Number),
    ]);
    let step = store.prepare(&shape);
    let (first, second) = pack_mixed_pieces(&mut store, &step);
    let table = store
        .population(&step, &[&first, &second])
        .expect("mixed pieces");
    let reader = store.read(&table);
    for (key, row) in [(7_u64, 4_u32), (100, 0), (7, 4)] {
        assert_eq!(
            reader.rows_of(ColumnNumber::from(2), CellWord::from(key)).0,
            &[RowNumber::from(row)]
        );
    }
    assert_eq!(kit.0.load(std::sync::atomic::Ordering::Relaxed), 1);
}

use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as _;
