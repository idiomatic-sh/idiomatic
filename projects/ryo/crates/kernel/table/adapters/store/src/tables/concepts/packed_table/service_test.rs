//! Unit tests for `packed_table` schema interning, population validation, overflow, and `renumber`.

use super::interface::PackedTableServicePort as _;
use super::types::{HomeFile, PackedTable, SchemaHash};
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort as _;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::{test_node, test_shape};
use instrumentation::Off;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::Half;
use ryo_table::table::types::PackedColumn;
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
fn a_declaration_is_told_by_its_content_not_by_the_room_it_was_in() {
    let rooms = crate::tables::concepts::worker_room::factory::new(Rc::default(), Off);
    let shape_a1 = test_shape(&[("x", CellKind::Number)]);
    let shape_a2 = test_shape(&[("x", CellKind::Number)]);
    let shape_b = test_shape(&[("y", CellKind::Number)]);
    let step_wrong = test_shape(&[("z", CellKind::Number)]);

    assert_eq!(SchemaHash::from(&shape_a1), SchemaHash::from(&shape_a2));
    let canon_1 = rooms.intern_shape(&shape_a1);
    let canon_2 = rooms.intern_shape(&shape_a2);
    assert_eq!(canon_1, canon_2);

    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let prep_a = store.prepare(&shape_a1);
    let prep_b = store.prepare(&shape_b);
    let prep_wrong = store.prepare(&step_wrong);

    // Build an empty piece of shape A and a non-empty piece of shape B.
    let empty_table_a = store.write(&prep_a, RowCount::from(0)).finish();
    let empty_a = match store.pack(
        &empty_table_a,
        CellWord::from(0_u64),
        [PackedColumn::Constant(NULL_WORD)],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack empty_a failed: {error:?}"),
    };
    let mut wb = store.write(&prep_b, RowCount::from(1));
    wb.row(&[CellWord::from(5_u64)]);
    let non_empty_b = match store.pack(
        &wb.finish(),
        CellWord::from(1_u64),
        [PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack non_empty_b failed: {error:?}"),
    };

    // Different first and second providers with a wrong step yield ProviderShapesDiffer carrying both.
    let err = store.population(&prep_wrong, &[&empty_a, &non_empty_b]);
    assert_eq!(
        err.err(),
        Some(TableError::ProviderShapesDiffer {
            existing: shape_a1.clone(),
            incoming: shape_b,
        })
    );

    // Agreeing providers differing from step yield ShapesDiffer.
    let err_step = store.population(&prep_wrong, &[&empty_a]);
    assert_eq!(err_step.err(), Some(TableError::ShapesDiffer));

    // Zero providers yield the prepared empty shape.
    let zero_pop = match store.population(&prep_wrong, &[]) {
        Ok(table) => table,
        Err(error) => panic!("empty population failed: {error:?}"),
    };
    assert_eq!(store.read(&zero_pop).rows(), RowCount::from(0));
    assert_eq!(store.read(&zero_pop).width(), Count::from(1));

    // Checked usize overflow without row allocation: TooManyRows on overflow, 2^32 succeeds on 64-bit.
    let room = Rc::new(WorkerRoom::default());
    let population = crate::tables::concepts::population::factory::new(
        Rc::new(crate::tables::concepts::worker_room::factory::new(
            Rc::clone(&room),
            Off,
        )),
        Rc::new(crate::tables::types_test::indexes()),
        Off,
    );
    let const_col: Arc<[Arc<StoredWords>]> = Arc::from([Arc::new(StoredWords::standalone(
        Words::Constant(CellWord::from(1_u64)),
    ))]);
    let huge_a = PackedTable::from_parts(
        shape_a1.clone(),
        RowCount::from(usize::MAX - 1),
        HomeFile(1),
        Arc::clone(&const_col),
    );
    let huge_b = PackedTable::from_parts(
        shape_a1.clone(),
        RowCount::from(2),
        HomeFile(2),
        Arc::clone(&const_col),
    );
    let overflow = population.assemble(&shape_a1, &[&huge_a, &huge_b]);
    assert_eq!(overflow.err(), Some(TableError::TooManyRows));

    #[cfg(target_pointer_width = "64")]
    {
        let half_32 = 1_usize << 31_u32;
        let big_1 = PackedTable::from_parts(
            shape_a1.clone(),
            RowCount::from(half_32),
            HomeFile(1),
            Arc::clone(&const_col),
        );
        let big_2 = PackedTable::from_parts(
            shape_a1.clone(),
            RowCount::from(half_32),
            HomeFile(2),
            const_col,
        );
        let assembled = match population.assemble(&shape_a1, &[&big_1, &big_2]) {
            Ok(pop) => pop,
            Err(error) => panic!("2^32 rows should succeed on 64-bit: {error:?}"),
        };
        assert_eq!(assembled.rows, RowCount::from(1_usize << 32_u32));
    }
}

/// Builds a packed 7-column block covering File, Node, Symbol (narrow & widen), Span, Number, Flag.
fn build_renumber_fixture(
    store: &mut impl ryo_table::worker_tables::interface::WorkerTablesServicePort<
        Packed = PackedTable,
        Prepared = crate::tables::concepts::prepared_shape::types::PreparedShape,
    >,
    prepared: &crate::tables::concepts::prepared_shape::types::PreparedShape,
) -> PackedTable {
    let mut writer = store.write(prepared, RowCount::from(3));
    writer.row(&[
        CellWord::from(1_u64),
        test_node(1, 10),
        CellWord::from(0_u64),
        CellWord::from(0_u64),
        CellWord::from(100_u64),
        CellWord::from(7_u64),
        CellWord::from(1_u64),
    ]);
    writer.row(&[
        CellWord::from(1_u64),
        test_node(2, 20),
        CellWord::from(1_u64),
        CellWord::from(1_u64),
        CellWord::from(200_u64),
        CellWord::from(8_u64),
        CellWord::from(0_u64),
    ]);
    writer.row(&[
        CellWord::from(1_u64),
        NULL_WORD,
        CellWord::from(2_u64),
        CellWord::from(2_u64),
        CellWord::from(300_u64),
        CellWord::from(9_u64),
        CellWord::from(1_u64),
    ]);
    let table = writer.finish();
    match store.pack(
        &table,
        CellWord::from(1_u64),
        [
            PackedColumn::Constant(CellWord::from(1_u64)),
            PackedColumn::Original,
            PackedColumn::Translated(vec![
                CellWord::from(0_u64),
                CellWord::from(3_u64),
                CellWord::from(4_u64),
            ]),
            PackedColumn::Original,
            PackedColumn::Original,
            PackedColumn::Original,
            PackedColumn::Original,
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    }
}

#[test]
fn renumber_maps_file_and_symbol_cells_and_keeps_the_rest() {
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
        ("file_const", CellKind::File),
        ("node", CellKind::Node),
        ("sym_narrow", CellKind::Symbol),
        ("sym_widen", CellKind::Symbol),
        ("span", CellKind::Span),
        ("num", CellKind::Number),
        ("flag", CellKind::Flag),
    ]);
    let prepared = store.prepare(&shape);
    let packed = build_renumber_fixture(&mut store, &prepared);
    assert!(packed.columns.len() >= 7, "seven-column fixture");
    let span_arc = Arc::clone(&packed.columns[4]);
    let num_arc = Arc::clone(&packed.columns[5]);
    let flag_arc = Arc::clone(&packed.columns[6]);

    let file_map = [Half::from(30), Half::from(40), Half::from(50)];
    let word_map = [
        Half::from(10),
        Half::from(5000),
        Half::from(100),
        Half::from(12),
        Half::from(11),
    ];
    let rooms = crate::tables::concepts::worker_room::factory::new(Rc::default(), Off);
    let service = super::factory::new(
        Rc::new(rooms),
        |block| crate::tables::concepts::packed_reader::factory::new(block, &Off),
        Off,
    );
    let direct = service.receive(
        &packed,
        FileRenumbering(&file_map),
        WordRenumbering(&word_map),
    );
    let remapped = store.renumber(
        packed,
        FileRenumbering(&file_map),
        WordRenumbering(&word_map),
    );
    assert!(
        remapped.columns.len() >= 7,
        "renumbering retains all seven columns"
    );
    assert_eq!(direct.home, HomeFile(40));
    assert_eq!(remapped.home, HomeFile(40));
    check_renumbered_values(&remapped);
    assert!(Arc::ptr_eq(&remapped.columns[4], &span_arc));
    assert!(Arc::ptr_eq(&remapped.columns[5], &num_arc));
    assert!(Arc::ptr_eq(&remapped.columns[6], &flag_arc));

    let empty_table = store.write(&prepared, RowCount::from(0)).finish();
    let empty_a = match store.pack(
        &empty_table,
        CellWord::from(9_u64),
        core::iter::repeat_with(|| PackedColumn::Constant(NULL_WORD)).take(7),
    ) {
        Ok(block) => block,
        Err(error) => panic!("empty pack failed: {error:?}"),
    };
    let empty_b = match store.pack(
        &empty_table,
        CellWord::from(9_u64),
        core::iter::repeat_with(|| PackedColumn::Constant(NULL_WORD)).take(7),
    ) {
        Ok(block) => block,
        Err(error) => panic!("empty pack b failed: {error:?}"),
    };
    assert!(Arc::ptr_eq(&empty_a.columns, &empty_b.columns));
    let empty_remapped = store.renumber(empty_a, FileRenumbering(&[]), WordRenumbering(&[]));
    assert_eq!(empty_remapped.home, HomeFile(0));
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&empty_remapped, &Off).rows(),
        RowCount::from(0)
    );
}

#[test]
fn renumber_maps_out_of_range_node_file_to_null() {
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("node", CellKind::Node)]);
    let prepared = store.prepare(&shape);
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[test_node(0, 11)]);
    writer.row(&[test_node(99, 22)]);
    let table = writer.finish();
    let packed = match store.pack(&table, CellWord::from(0_u64), [PackedColumn::Original]) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    let file_map = [Half::from(7)];
    let remapped = store.renumber(packed, FileRenumbering(&file_map), WordRenumbering(&[]));
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&remapped, &Off)
            .cell(RowNumber::from(0), ColumnNumber::from(0)),
        test_node(7, 11)
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&remapped, &Off)
            .cell(RowNumber::from(1), ColumnNumber::from(0)),
        NULL_WORD
    );
}

use crate::tables::concepts::population::interface::PopulationServicePort as _;

fn check_renumbered_values(remapped: &PackedTable) {
    assert!(
        remapped.columns.len() >= 4,
        "file, node and two symbol columns"
    );
    let reader = crate::tables::concepts::packed_reader::factory::new(remapped, &Off);
    assert!(matches!(remapped.columns[0].words, Words::Constant(_)));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(40_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(1)),
        test_node(40, 10)
    );
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(1)),
        test_node(50, 20)
    );
    assert_eq!(
        reader.cell(RowNumber::from(2), ColumnNumber::from(1)),
        NULL_WORD
    );
    assert!(matches!(remapped.columns[2].words, Words::Byte(_, _)));
    assert_eq!(remapped.columns[2].words.payload_bytes(), Count::from(3));
    assert!(matches!(remapped.columns[3].words, Words::Short(_, _)));
    assert_eq!(remapped.columns[3].words.payload_bytes(), Count::from(6));
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(3)),
        CellWord::from(5000_u64)
    );
}

#[test]
fn reads_and_remaps_the_home_file() {
    let rooms = crate::tables::concepts::worker_room::factory::new(Rc::default(), Off);
    check(&super::factory::new(
        Rc::new(rooms),
        |block| crate::tables::concepts::packed_reader::factory::new(block, &Off),
        Off,
    ));
}

fn check(service: &impl super::interface::PackedTableServicePort) {
    let shape = test_shape(&[("file", CellKind::File)]);
    let column = StoredWords::standalone(Words::Constant(1_u64.into()));
    let packed =
        PackedTable::from_parts(shape, 2.into(), HomeFile(1), Arc::from([Arc::new(column)]));
    assert_eq!(
        service.inspect(&packed).cell(1.into(), 0.into()),
        CellWord::from(1_u64)
    );
    let files = [Half::from(0), Half::from(42)];
    let remapped = service.receive(&packed, FileRenumbering(&files), WordRenumbering(&[]));
    assert_eq!(
        service
            .receive(&packed, FileRenumbering(&files), WordRenumbering(&[]))
            .home,
        HomeFile(42)
    );
    assert_eq!(
        service.inspect(&remapped).cell(1.into(), 0.into()),
        CellWord::from(42_u64)
    );
}
