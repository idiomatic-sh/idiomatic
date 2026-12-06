//! table contract checks.
use crate::support::tables::fake::input::*;
use crate::support::tables::fake::{CountingStore, charge};
use ryo_table::{
    AnswerLocation, AnswerWrite as _, CellKind, CellWord, ColumnNumber, ColumnRead as _,
    FileRenumbering, Half, KeyReach, PopulationEquality, RowHit, RowNumber, StoredRead as _,
    TableError, TableFill, TableRead as _, TableWrite, Tables as _, WordRenumbering,
};
use std::rc::Rc;

/// Check dimension errors before installing a snapshot.
#[test]
fn a_fill_of_the_wrong_shape_is_refused() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    assert_eq!(
        fill(&mut store, &schema, &[numbers(&[1])]).expect_err("wrong width"),
        TableError::WrongColumnCount {
            filled: 1.into(),
            shape: 2.into()
        },
        "count"
    );
    assert_eq!(
        fill(&mut store, &schema, &[numbers(&[1]), numbers(&[])]).expect_err("wrong lengths"),
        TableError::UnequalColumnLengths,
        "length"
    );
    let empty = fill(&mut store, &schema, &[]).expect("empty fill");
    assert_eq!(usize::from(store.raw(&empty).rows()), 0, "empty rows");
    assert_eq!(usize::from(store.raw(&empty).width()), 2, "empty shape");
}

/// Post-fill binding installs the live dictionary including own ids.
#[test]
fn a_filled_symbol_cell_reads_as_its_run_word() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Symbol, CellKind::Node]);
    let fact = fill(
        &mut store,
        &schema,
        &[
            numbers(&[0, 3, 0xffff_0017, u64::from(u32::MAX)]),
            numbers(&[(1_u64 << 32_i32) | 5, 7, 9, u64::MAX]),
        ],
    )
    .expect("valid fact");
    assert!(
        !fact.translated(0),
        "filled symbol cells initially use the borrowed dictionary"
    );
    assert!(
        fact.payload(0).1 >= 4,
        "the full source payload was retained"
    );
    store.bind_words(&fact, dictionary);
    assert_rows(
        &store.read(&store.bound(&fact)),
        &[&[11, 5], &[77, 7], &[88, 9], &[999, u64::MAX]],
    );
}

/// File reach selects matching pieces in order, including disjoint repeated homes.
#[test]
fn a_key_reads_only_its_files_pieces() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Node, CellKind::Number]);
    let first = piece(&mut store, &schema, 0, &[&[1, 11]]);
    let second = piece(&mut store, &schema, 1, &[&[2, 22]]);
    let column = piece(&mut store, &schema, 0, &[&[3, 33]]);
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

/// Require the reader and projection to be copyable.
#[test]
fn a_reader_and_a_cursor_are_copy() {
    fn check_port<S: ryo_table::Tables>(store: &S, table: &S::Table) {
        fn copied<T: Copy>(value: T) -> T {
            value
        }
        let reader = store.read(table);
        let cursor = reader.column(0.into());
        assert_eq!(
            copied(reader).cell(0.into(), 0.into()),
            copied(cursor).at(0.into())
        );
    }
    let mut store = CountingStore::default();
    let table = written(&mut store, &shape(&[CellKind::Number]), 1);
    check_port(&store, &table);
}

/// Distinct retains the first instance and original order.
#[test]
fn a_repeated_row_is_kept_once_the_first_in_place() {
    for width in [1, 2, 6] {
        let mut store = CountingStore::default();
        let schema = shape(&vec![CellKind::Number; width]);
        let first = vec![4; width];
        let mut second = first.clone();
        second[width - 1] = 0;
        let column = vec![7; width];
        let table = rows(
            &mut store,
            &schema,
            &[&first, &second, &first, &column, &second],
        );
        let result = store.distinct(table);
        assert_rows(&store.read(&result), &[&first, &second, &column]);
    }
}

/// A prefix writer takes complete computed columns by ownership.
#[test]
fn a_writer_carries_columns_then_takes_whole_columns() {
    for count in [0_usize, 1] {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number; 3]);
        let table = written(&mut store, &shape(&[CellKind::Number]), count);
        let mut writer = store.write_prefix(&schema, count.into(), 1.into());
        writer.append(&store.read(&table));
        for word in [17, 23] {
            let mut value = TableFill::take(&mut writer);
            assert_eq!(value.capacity(), 0, "no cold tail room");
            value.resize(count, word.into());
            TableWrite::column(&mut writer, value);
        }
        let result = writer.finish();
        assert_eq!(
            usize::from(store.read(&result).width()),
            3,
            "preserved width"
        );
        if count == 1 {
            assert_rows(&store.read(&result), &[&[0, 17, 23]]);
        }
    }
}

/// A boxed answer owns both payload and typed coordinates.
#[test]
fn answers_read_as_the_located_table() {
    fn sendable<T>(_: &T)
    where
        T: Send + Sync + 'static,
    {
    }
    let mut store = CountingStore::default();
    let kinds = [
        CellKind::Node,
        CellKind::Symbol,
        CellKind::File,
        CellKind::Span,
        CellKind::Number,
        CellKind::Flag,
    ];
    let schema = shape(&kinds);
    let mut writer = store.write_answers(&schema, 3.into());
    for (line, column) in [(17, 3), (8, 29), (0, 0)] {
        writer.answer(
            numbers(&[1, 2, 3, 4, 5, 1]).into_boxed_slice(),
            AnswerLocation {
                line: line.into(),
                column: column.into(),
            },
        );
    }
    let answers = writer.finish();
    sendable(&answers);
    assert_rows(
        &answers,
        &[
            &[1, 2, 3, 4, 5, 1, 17, 3],
            &[1, 2, 3, 4, 5, 1, 8, 29],
            &[1, 2, 3, 4, 5, 1, 0, 0],
        ],
    );
    for (index, key) in kinds.into_iter().chain([CellKind::Number; 2]).enumerate() {
        assert_eq!(
            answers.kind(ord(index).into()),
            key,
            "kind at logical ordinal"
        );
    }
}

/// Append reads only cursor cells.
#[test]
fn append_adds_every_row_of_a_reader() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = written(&mut store, &schema, 3);
    let mut writer = store.write(&schema, 4.into());
    writer.row(&[9.into()]);
    writer.append(&store.read(&table));
    assert_eq!(store.snapshot(), [0, 0, 0, 3, 1, 3], "append crossings");
    assert_rows(&store.read(&writer.finish()), &[&[9], &[0], &[1], &[2]]);
}

/// Calibrate all four disjoint counters using actual reads.
#[test]
fn crossings_count_each_call_once() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let raw = fill(&mut store, &schema, &[numbers(&[7])]).expect("valid fill");
    let owned = written(&mut store, &schema, 1);
    let fact = store.read(&raw);
    let normal = store.read(&owned);
    let column = 0.into();
    let row = 0.into();
    let before = store.snapshot();
    assert_eq!(fact.cell(row, column), 7.into(), "fact scalar");
    for _ in 0_i32..2_i32 {
        assert_eq!(fact.column(column).at(row), 7.into(), "fact cursor");
    }
    for _ in 0_i32..3_i32 {
        assert_eq!(normal.cell(row, column), 0.into(), "owned scalar");
    }
    for _ in 0_i32..4_i32 {
        assert_eq!(normal.column(column).at(row), 0.into(), "owned cursor");
    }
    let after = store.snapshot();
    let deltas: [usize; 6] = std::array::from_fn(|index| after[index] - before[index]);
    assert_eq!(
        deltas,
        [1, 2, 3, 4, 0, 0],
        "reads and independent set counters"
    );
    let [fact_cell, fact_at, owned_cell, owned_at, _, _] = deltas;
    assert_eq!(
        (fact_cell + owned_cell, fact_at + owned_at),
        (4, 6),
        "totals"
    );
}

/// Fact reads never cross the owned boundary.
#[test]
fn fact_reads_stay_borrowed() {
    for count in [1000, 4000] {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        let col: Vec<_> = (0..ord(count)).map(|row| u64::from(row).into()).collect();
        let table = fill(&mut store, &schema, &[col]).expect("filled rows");
        let row = store.read(&table);
        let cursor = row.column(0.into());
        for index in 0..ord(count) {
            let word = CellWord::from(u64::from(index));
            assert_eq!(row.cell(index.into(), 0.into()), word, "fact scalar");
            assert_eq!(cursor.at(index.into()), word, "fact cursor");
        }
        assert_eq!(
            store.snapshot(),
            [count, count, 0, 0, 0, 0],
            "actual fact and owned reads"
        );
        store.release(table);
    }
}

/// Rows and cursor words agree with written values after namespace translation.
#[test]
fn file_columns_match_owned_cells_in_the_executor_namespace() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Node, CellKind::Symbol]);
    let fact = fill(
        &mut store,
        &schema,
        &[
            numbers(&[(3_u64 << 32_i32) | 5, u64::MAX]),
            numbers(&[3, u64::from(u32::MAX)]),
        ],
    )
    .expect("valid fact");
    store.bind_words(&fact, dictionary);
    let owned = rows(&mut store, &schema, &[&[5, 77], &[u64::MAX, 999]]);
    let fact = store.bound(&fact);
    let first = store.read(&owned);
    let second = store.read(&fact);
    for row in [0, 1].map(RowNumber::from) {
        for column in [0, 1].map(ColumnNumber::from) {
            assert_eq!(
                first.cell(row, column),
                second.cell(row, column),
                "scalar equivalence"
            );
            assert_eq!(
                first.column(column).at(row),
                second.column(column).at(row),
                "cursor equivalence"
            );
        }
    }
}

/// Find short circuits only after the secondary predicate hits.
#[test]
fn find_stops_at_the_first_hit() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Flag]);
    let table = rows(&mut store, &schema, &[&[1, 0], &[1, 0], &[1, 1], &[1, 1]]);
    let read = store.read(&table);
    let mut seen = Vec::new();
    assert_eq!(
        read.find(0.into(), 2.into(), |_| panic!("unequal constant")),
        RowHit::Miss,
        "constant mismatch"
    );
    assert_eq!(
        read.find(0.into(), 1.into(), |row| {
            seen.push(row);
            if read.cell(row, 1.into()) == 1.into() {
                RowHit::Hit
            } else {
                RowHit::Miss
            }
        }),
        RowHit::Hit,
        "first secondary hit"
    );
    assert_eq!(seen, [0, 1, 2].map(RowNumber::from), "short circuit order");
}

/// Gather uses one cursor per requested column and preserves selection order.
#[test]
fn gather_appends_rows_by_cursor() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Flag]);
    let table = rows(&mut store, &schema, &[&[8, 1], &[3, 0]]);
    let mut writer = store.write(&schema, 2.into());
    writer.gather(
        &store.read(&table),
        &[1.into(), 0.into()],
        &[1.into(), 0.into()],
    );
    assert_eq!(store.snapshot(), [0, 0, 0, 4, 1, 4], "gather crossings");
    assert_rows(&store.read(&writer.finish()), &[&[0, 3], &[1, 8]]);
}

/// Matching replaces earlier output.
#[test]
fn matching_lists_the_rows_of_one_key() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = rows(&mut store, &schema, &[&[9], &[3], &[9]]);
    let mut hits = vec![9.into()];
    store.read(&table).matching(0.into(), 9.into(), &mut hits);
    assert_eq!(hits, [0, 2].map(RowNumber::from), "ordinals replaced");
}

/// Equality compares boundaries, values, shape and original home.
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
    let all = [0, 1, 2, 3, 4, 5].map(ColumnNumber::from);
    let mut mapper = Numbers::default();
    let packed = store
        .pack(&table, 0.into(), &all, &mut mapper)
        .expect("pack");
    let got = store.renumber(
        packed,
        FileRenumbering(&[0, 0, 7].map(Half::from)),
        WordRenumbering(&[0, 0, 0, 0, 0, 11].map(Half::from)),
    );
    assert_rows(
        &got,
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
        .pack(&empty, 1.into(), &all, &mut mapper)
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

/// Logical cell charge is independent of payload materialization.
#[test]
fn retention_charge_saturates() {
    let mut store = CountingStore::default();
    for (width, count, expected) in [(0, 0, 0), (0, 3, 3), (2, 0, 0), (2, 3, 6)] {
        let table = written(&mut store, &shape(&vec![CellKind::Number; width]), count);
        assert_eq!(usize::from(store.cells(&table)), expected, "logical charge");
    }
    assert_eq!(
        charge(usize::MAX, 2),
        usize::MAX,
        "saturating logical charge"
    );
}

/// The all-unique fast path preserves identity.
#[test]
fn rows_without_repeats_are_kept_as_they_are() {
    let mut store = CountingStore::default();
    let table = written(&mut store, &shape(&[CellKind::Number]), 9);
    let result = store.distinct(Rc::clone(&table));
    assert!(
        Rc::ptr_eq(&table, &result),
        "all-unique input returned directly"
    );
}

/// A stored read exposes the requested ordinal.
#[test]
fn the_cell_at_a_column_is_the_value_there() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Flag]);
    let table = rows(&mut store, &schema, &[&[4, 1], &[9, 0]]);
    assert_eq!(
        store.read(&table).cell(1.into(), 0.into()),
        9.into(),
        "cell at ordinal"
    );
}
