//! Unit tests for `Store` (`PackTablesServicePort` + `WorkerTablesServicePort`) lifecycle, packing, release, and cross-worker reads.

use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// Builds a two-column `(id: Number, tag: Number)` shape.
fn pair_shape() -> Shape {
    test_shape(&[("id", CellKind::Number), ("tag", CellKind::Number)])
}

/// Opens a worker store on a fresh `Stores` factory.
fn open_store() -> impl ryo_table::worker_tables::interface::WorkerTablesServicePort<
    Packed = crate::tables::concepts::packed_table::types::PackedTable,
    Prepared = crate::tables::concepts::prepared_shape::types::PreparedShape,
    Table = crate::tables::concepts::worker_table::interface::WorkerTable<
        impl crate::tables::concepts::worker_table::interface::WorkerTableServicePort,
    >,
> {
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    stores.worker(WorkerShare(Count::from(1)))
}

#[test]
fn appended_rows_are_read_back() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut filler = store.write_filled(&prepared);
    filler.column(vec![CellWord::from(10_u64), CellWord::from(20_u64)]);
    filler.column(vec![CellWord::from(100_u64), CellWord::from(200_u64)]);
    let validated = match filler.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("unexpected fill error: {error:?}"),
    };
    let table = store.bound(&validated);
    let reader = store.read(&table);
    assert_eq!(reader.rows(), RowCount::from(2));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(10_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(1)),
        CellWord::from(200_u64)
    );
}

#[test]
fn the_next_file_replaces_the_rows_of_the_one_before() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());

    let mut first = store.write(&prepared, RowCount::from(1));
    first.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let first_table = first.finish();
    store.release(first_table);

    let mut second = store.write(&prepared, RowCount::from(1));
    second.row(&[CellWord::from(9_u64), CellWord::from(10_u64)]);
    let second_table = second.finish();
    let reader = store.read(&second_table);
    assert_eq!(reader.rows(), RowCount::from(1));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(9_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(10_u64)
    );
}

#[test]
fn releasing_before_appending_keeps_nothing() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[CellWord::from(3_u64), CellWord::from(4_u64)]);
    let table = writer.finish();
    store.release(table);

    let empty = store.write(&prepared, RowCount::from(0)).finish();
    assert_eq!(store.read(&empty).rows(), RowCount::from(0));
}

#[test]
fn words_wait_in_a_bucket_until_the_finish() {
    let shape = pair_shape();
    let packed = {
        let mut worker = open_store();
        let prepared = worker.prepare(&shape);
        let mut writer = worker.write(&prepared, RowCount::from(2));
        writer.row(&[CellWord::from(5_u64), CellWord::from(50_u64)]);
        writer.row(&[CellWord::from(6_u64), CellWord::from(60_u64)]);
        let table = writer.finish();
        let cols = worker.columns(&table);
        assert_eq!(cols.rows(), RowCount::from(2));
        match worker.pack(
            &table,
            CellWord::from(1_u64),
            [PackedColumn::Original, PackedColumn::Original],
        ) {
            Ok(block) => block,
            Err(error) => panic!("pack failed: {error:?}"),
        }
    };
    // Original worker store is dropped; packed block still reads back on another store.
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off).rows(),
        RowCount::from(2)
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
            .cell(RowNumber::from(1), ColumnNumber::from(1)),
        CellWord::from(60_u64)
    );
    let mut coordinator = open_store();
    let prepared = coordinator.prepare(&shape);
    let pop = match coordinator.population(&prepared, &[&packed]) {
        Ok(table) => table,
        Err(error) => panic!("population failed: {error:?}"),
    };
    assert_eq!(
        coordinator
            .read(&pop)
            .cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(5_u64)
    );
}

#[test]
fn a_worker_finished_on_its_own_holds_what_it_kept() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut writer = store.write(&prepared, RowCount::from(3));
    writer.row(&[CellWord::from(100_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(101_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(102_u64), CellWord::from(7_u64)]);
    let table = writer.finish();
    let packed = match store.pack(
        &table,
        CellWord::from(2_u64),
        [
            PackedColumn::Original,
            PackedColumn::Constant(CellWord::from(7_u64)),
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off).width(),
        Count::from(2)
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off).rows(),
        RowCount::from(3)
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
            .kind(ColumnNumber::from(0)),
        CellKind::Number
    );
}

#[test]
fn packed_words_come_back_as_the_words_kept() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut writer = store.write(&prepared, RowCount::from(3));
    writer.row(&[CellWord::from(100_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(101_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(102_u64), CellWord::from(7_u64)]);
    let table = writer.finish();
    let packed = match store.pack(
        &table,
        CellWord::from(2_u64),
        [
            PackedColumn::Original,
            PackedColumn::Constant(CellWord::from(7_u64)),
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    for row in 0_u32..3 {
        assert_eq!(
            crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
                .cell(RowNumber::from(row), ColumnNumber::from(0)),
            CellWord::from(100_u64 + u64::from(row))
        );
        assert_eq!(
            crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
                .cell(RowNumber::from(row), ColumnNumber::from(1)),
            CellWord::from(7_u64)
        );
    }
}

#[test]
fn succeeds_empty_worker_release_and_borrow_finish() {
    let pool = crate::tables::types_test::pool::new(Off);
    let stores = crate::tables::types_test::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(&pair_shape());

    // a_worker_that_wrote_nothing_has_no_rows_to_read
    let empty = store.write(&prepared, RowCount::from(0)).finish();
    assert_eq!(store.read(&empty).rows(), RowCount::from(0));
    store.release(empty);

    // release_bounds_all_column_capacities_then_reads_next_file
    let mut writer = store.write(&prepared, RowCount::from(16));
    writer.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let t1 = writer.finish();
    store.release(t1);

    let mut next_writer = store.write(&prepared, RowCount::from(16));
    next_writer.row(&[CellWord::from(42_u64), CellWord::from(43_u64)]);
    let t2 = next_writer.finish();

    // the_finish_hands_out_a_stored_population_as_a_borrow_not_a_copy
    let packed = match store.pack(
        &t2,
        CellWord::from(3_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    let pop = match store.population(&prepared, &[&packed]) {
        Ok(table) => table,
        Err(error) => panic!("population failed: {error:?}"),
    };
    // Reading pieces directly lends the packed block without materializing full storage.
    let mut pieces = store.pieces(&pop, ColumnNumber::from(0), CellWord::from(42_u64));
    let piece = pieces.next().expect("one piece");
    assert_eq!(
        piece.cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(43_u64)
    );
}

#[test]
fn missing_pack_descriptor_reports_both_widths_without_consuming_the_source() {
    let mut store = open_store();
    let shape = store.prepare(&pair_shape());
    let mut writer = store.write(&shape, RowCount::from(1));
    let key = CellWord::from(17_u64);
    writer.row(&[CellWord::from(1_u64), key]);
    let table = writer.finish();
    let result = store.pack(&table, CellWord::from(1_u64), [PackedColumn::Original]);
    assert_eq!(
        result.err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2)
        })
    );
    let packed = store
        .pack(
            &table,
            CellWord::from(1_u64),
            [
                PackedColumn::Constant(CellWord::from(3_u64)),
                PackedColumn::Original,
            ],
        )
        .expect("retry with both descriptors");
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
            .cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(3_u64)
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        key
    );
}

#[test]
fn packing_a_bound_symbol_column_translates_it_once_in_source_order() {
    use instrumentation::recording::Recorder;
    use ryo_table::table::types::Half;
    use ryo_table::table::types::WordRenumbering;
    let recorder = Recorder::default();
    let factory = crate::tables::types_test::stores(
        crate::tables::types_test::pool::new(recorder.clone()),
        recorder.clone(),
    );
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let step = store.prepare(&test_shape(&[("word", CellKind::Symbol)]));
    let mut fill = store.write_filled(&step);
    fill.column([1_u64, 0, 1, 99].map(CellWord::from).to_vec());
    let slot = fill.filled().expect("valid symbol column");
    store.bind_words(&slot, {
        crate::tables::types_test::table().word_map(
            WordRenumbering(&[Half::from(27), Half::from(42)]),
            crate::tables::types_test::table().reserved_words(91.into()),
        )
    });
    let table = store.bound(&slot);
    let packed = store
        .pack(&table, 1.into(), [PackedColumn::Original])
        .expect("bound table");
    for (row, expected) in (0_u32..).zip([42_u64, 27, 42, 91]) {
        assert_eq!(
            crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
                .cell(row.into(), 0.into()),
            expected.into()
        );
    }
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["table.word_map.translate"].calls,
        1
    );
}

use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::table::interface::TableServicePort as _;

#[test]
fn worker_publishes_and_receives_the_same_ordered_rows() {
    use crate::tables::{concepts, types_test};
    use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
    use std::rc::Rc;
    let probe = SpanProbe::default();
    let pool = types_test::pool::new(probe.clone());
    let share = pool.share(WorkerShare(1.into()));
    let room = Rc::default();
    let context = types_test::context_with_instruments(
        pool.for_share(&share),
        Rc::clone(&room),
        probe.clone(),
    );
    let rooms = Rc::new(concepts::worker_room::factory::new(room, probe.clone()));
    let operations = super::interface::Operations {
        distinct: concepts::distinct::factory::new(
            Rc::clone(&context),
            types_test::table().row_key(),
            probe.clone(),
        ),
        shapes: concepts::prepared_shape::factory::new(Off),
        readers: concepts::worker_reader::factory::new(probe.clone()),
        writers: concepts::worker_writer::factory::new(Rc::clone(&context), probe.clone()),
        answers: concepts::answer_rows::factory::new(
            |shape, room_count| {
                concepts::answer_writer::factory::new(
                    shape,
                    room_count,
                    |decl, rows| concepts::answer_reader::factory::new(decl, rows, &Off),
                    &Off,
                )
            },
            Off,
        ),
    };
    let storage = super::interface::ColumnStorage {
        encoder: concepts::packed_words::factory::new(Off),
        receiver: concepts::packed_table::factory::new(
            rooms,
            |block| concepts::packed_reader::factory::new(block, &Off),
            Off,
        ),
        translator: types_test::table(),
        share,
    };
    check(
        &mut super::factory::new(context, Clone::clone(&probe), operations, storage),
        &probe,
    );
}

use super::super::packed_table::types::HomeFile;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::{
    AnswerLocation, FileRenumbering, Half, KeyReach, PopulationEquality, WordBinding,
    WordRenumbering,
};

use crate::tables::types_test::{SpanProbe, row_span};
use instrumentation::point_literal;
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;

fn check<C>(
    service: &mut (
             impl super::interface::StoreServicePort
             + ryo_table::worker_tables::interface::WorkerTablesServicePort<
        Packed = super::super::packed_table::types::PackedTable,
        Prepared = super::super::prepared_shape::types::PreparedShape,
        Table = super::super::worker_table::interface::WorkerTable<C>,
    >
         ),
    probe: &SpanProbe,
) where
    C: super::super::worker_table::interface::WorkerTableServicePort,
{
    use PackedColumn::Original;
    let shape = test_shape(&[("symbol", CellKind::Symbol)]);
    let width = Count::from(1);
    let rows = RowCount::from(3);
    let origin = CellWord::from(1_u64);
    let symbol = CellWord::from(2_u64);
    let column = ColumnNumber::from(0);
    let key = CellWord::from(9_u64);
    assert_eq!(service.prepare(&shape).shape, shape);
    let prepared = service.prepare(&shape);
    let mut writer = service.write(&prepared, rows);
    TableWriteServicePort::column(&mut writer, vec![symbol, origin, symbol]);
    let table = writer.finish();
    assert_eq!(service.read(&table).cell(0.into(), column), symbol);
    assert_eq!(service.columns(&table).rows(), rows);
    let keys = vec![origin, symbol];
    assert_eq!(service.each_key(&table, column).collect::<Vec<_>>(), keys);
    assert_eq!(
        RowCount::from(&service.distinct(table.clone())),
        RowCount::from(2)
    );
    assert_eq!(service.reach(&table, column), KeyReach::EveryPiece);
    let storage = &table.inner.as_ref().expect("source").storage;
    let wrong = TableError::WrongColumnCount {
        filled: 0.into(),
        shape: width,
    };

    assert_eq!(
        service
            .pack_columns(storage, &shape, width, rows, origin, [])
            .map(|block| block.rows),
        Err(wrong.clone())
    );
    assert_eq!(
        service
            .pack_columns(storage, &shape, width, rows, origin, [Original])
            .map(|block| block.rows),
        Ok(rows)
    );
    assert_eq!(
        service.pack(&table, origin, []).map(|block| block.rows),
        Err(wrong)
    );
    assert_eq!(
        service
            .pack(&table, origin, [Original])
            .map(|block| block.rows),
        Ok(rows)
    );
    let packed = service.pack(&table, origin, [Original]).expect("packed");
    assert_eq!(service.packed(&packed).cell(1.into(), column), origin);
    let files = FileRenumbering(&[Half::from(0), Half::from(4)]);
    let words = WordRenumbering(&[Half::from(0), Half::from(6), Half::from(9)]);
    let home = HomeFile(4);
    assert_eq!(service.renumber(packed.clone(), files, words).home, home);
    let received = service.renumber(packed, files, words);
    let pieces = [&received];
    let collection = service.population(&prepared, &pieces).expect("population");
    let counts = service
        .pieces(&collection, column, key)
        .map(|piece| piece.rows());
    assert_eq!(counts.collect::<Vec<_>>(), vec![rows]);
    assert_eq!(service.read(&collection).cell(0.into(), column), key);
    let incompatible = service.prepare(&pair_shape());
    assert_eq!(
        service.population(&incompatible, &pieces).err(),
        Some(TableError::ShapesDiffer)
    );
    let mut retained = service.write_retained(&prepared, 1.into());
    retained.row(&[key]);
    let retained_table = retained.finish();
    let mut prefix = service.write_prefix(&prepared, width, 1.into());
    prefix.row(&[key]);
    let same = PopulationEquality::Same;
    assert_eq!(service.same_rows(&prefix.finish(), &retained_table), same);
    let mut filler = service.write_filled(&prepared);
    filler.column(vec![symbol]);
    let slot = filler.filled().expect("validated fill");
    assert_eq!(service.raw(&slot).cell(0.into(), column), symbol);
    let dictionary = crate::tables::types_test::table();
    let map = dictionary.word_map(words, dictionary.reserved_words(91.into()));
    let bound = WordBinding::Bound;
    assert_ne!(service.words_bound(&slot), bound);
    service.bind_words(&slot, map);
    assert_eq!(service.words_bound(&slot), bound);
    assert_eq!(RowCount::from(&service.bound(&slot)), RowCount::from(1));
    let translated = service.bound(&slot);
    assert_eq!(service.same_rows(&translated, &retained_table), same);
    let mut answers = service.write_answers(&prepared, 1.into());
    answers.answer(Box::new([key]), answer_location());
    let published = answers.finish();
    assert_eq!(published.cell(0.into(), 1.into()), CellWord::from(7_u64));
    let released = Some(row_span(point_literal(b"store.tables.release"), 1, 0));
    assert_ne!(probe.last(), released);
    service.release(retained_table);
    assert_eq!(probe.last(), released);
}

fn answer_location() -> AnswerLocation {
    AnswerLocation {
        line: 7.into(),
        column: 3.into(),
    }
}

/// Observe the table itself separately from the recorded release span.
#[test]
fn release_drops_only_the_supplied_owner_and_returns_the_final_buffer() {
    let mut service = open_store();
    let shape = test_shape(&[("symbol", CellKind::Symbol)]);
    let prepared = service.prepare(&shape);
    let key = CellWord::from(9_u64);
    let mut retained = service.write_retained(&prepared, 1.into());
    retained.row(&[key]);
    let retained_table = retained.finish();
    let ownership = std::rc::Rc::downgrade(retained_table.inner.as_ref().expect("retained"));
    let shared = retained_table.clone();
    assert_eq!(ownership.strong_count(), 2);
    service.release(shared);
    assert_eq!(ownership.strong_count(), 1);
    assert_eq!(service.read(&retained_table).cell(0.into(), 0.into()), key);
    assert_ne!(ownership.strong_count(), 0);
    service.release(retained_table);
    assert_eq!(ownership.strong_count(), 0);
    let mut writer = service.write_filled(&prepared);
    assert_eq!(writer.take().capacity(), 1);
}

/// Distinct keys are visited in sorted order, but deduplication retains first appearances.
#[test]
fn distinct_preserves_first_occurrence_order() {
    let mut service = open_store();
    let shape = test_shape(&[("symbol", CellKind::Symbol)]);
    let prepared = service.prepare(&shape);
    let origin = CellWord::from(1_u64);
    let symbol = CellWord::from(2_u64);
    let column = ColumnNumber::from(0);
    let mut writer = service.write(&prepared, 3.into());
    TableWriteServicePort::column(&mut writer, vec![symbol, origin, symbol]);
    let table = writer.finish();
    assert_eq!(
        service.each_key(&table, column).collect::<Vec<_>>(),
        vec![origin, symbol]
    );
    let dedup = service.distinct(table.clone());
    assert_eq!(
        service.same_rows(&dedup, &table),
        PopulationEquality::Different
    );
    let reader = service.read(&dedup);
    assert_eq!(reader.rows(), RowCount::from(2));
    assert_eq!(reader.cell(0.into(), column), symbol);
    assert_eq!(reader.cell(1.into(), column), origin);
    assert_eq!(service.read(&table).rows(), RowCount::from(3));
}
