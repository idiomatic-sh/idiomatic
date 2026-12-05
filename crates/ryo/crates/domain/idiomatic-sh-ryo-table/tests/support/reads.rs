//! Behavioral and allocation checks over the public traits and a private store.
use super::store::model::{CountingStore, Factory, LocalTable, charge, sum_rows};
use ryo_table::table::schema as table_schema;
use ryo_table::table::service as table;
use ryo_table::{
    AnswerLocation, AnswerWrite as _, CarryNumbers, CellKind, CellWord, ColumnNumber,
    ColumnRead as _, FileRenumbering, Half, KeyReach, PopulationEquality, RowHit, RowNumber, Shape,
    ShapeColumn, StoreFactory as _, StoredRead, TableError, TableFill, TableRead as _, TableWrite,
    Tables, WordMap, WordRenumbering, WorkerShare,
};
use std::cell::Cell;
use std::rc::Rc;

/// Fixture ordinal that fits a table's typed row or column.
fn ord(index: usize) -> u32 {
    u32::try_from(index).expect("fixture ordinal")
}
/// Only test fixture columns receive generated names.
pub(crate) fn shape(kinds: &[CellKind]) -> Shape {
    Shape::from(
        kinds
            .iter()
            .enumerate()
            .map(|(index, &kind)| ShapeColumn {
                name: format!("c{index}").into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}
/// Build concrete words from the sample.
pub(crate) fn numbers(raw: &[u64]) -> Vec<CellWord> {
    raw.iter().copied().map(CellWord::from).collect()
}
/// Write a numbered first column for allocation checks.
pub(crate) fn written(store: &mut CountingStore, schema: &Shape, count: usize) -> Rc<LocalTable> {
    let mut writer = store.write(schema, count.into());
    let mut row = vec![CellWord::default(); table_schema::columns(schema).len()];
    for index in 0..count {
        row.fill(u64::from(ord(index)).into());
        writer.row(&row);
    }
    writer.finish()
}
/// Write exactly the supplied logical rows.
fn rows(store: &mut CountingStore, schema: &Shape, input: &[&[u64]]) -> Rc<LocalTable> {
    let mut writer = store.write(schema, input.len().into());
    for row in input {
        writer.row(&numbers(row));
    }
    writer.finish()
}
/// Transfer whole columns through a fresh filler.
pub(crate) fn fill(
    store: &mut CountingStore,
    schema: &Shape,
    cols: &[Vec<CellWord>],
) -> Result<Rc<LocalTable>, TableError> {
    let mut writer = store.write_filled(schema, cols.first().map_or(0, Vec::len).into());
    for col in cols {
        let mut data = TableFill::take(&mut writer);
        data.extend_from_slice(col);
        TableFill::column(&mut writer, data);
    }
    store.filled(writer)
}
/// Read and compare the whole table through the port.
fn assert_rows(read: &impl StoredRead, expected: &[&[u64]]) {
    assert_eq!(usize::from(read.rows()), expected.len(), "row count");
    for (ri, row) in expected.iter().enumerate() {
        assert_eq!(usize::from(read.width()), row.len(), "logical width");
        for (ci, &word) in row.iter().enumerate() {
            assert_eq!(
                read.cell(ord(ri).into(), ord(ci).into()),
                word.into(),
                "cell ({ri},{ci})"
            );
        }
    }
}
/// Simple run dictionary containing base, own, reserved and absent ids.
fn dictionary() -> WordMap {
    let mut reserved = table::reserved_words(999.into());
    table::reserve(&mut reserved, 0xffff_0017.into(), 88.into());
    let mut map = table::word_map(WordRenumbering(&[11, 22, 33].map(Half::from)), reserved);
    table::own(&mut map, 3.into(), 77.into());
    map
}
/// A stored read exposes the requested ordinal.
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
/// Distinct retains the first instance and original order.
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
/// The all-unique fast path preserves identity.
fn rows_without_repeats_are_kept_as_they_are() {
    let mut store = CountingStore::default();
    let table = written(&mut store, &shape(&[CellKind::Number]), 9);
    let result = store.distinct(Rc::clone(&table));
    assert!(
        Rc::ptr_eq(&table, &result),
        "all-unique input returned directly"
    );
}
/// Require the reader and projection to be copyable.
fn a_reader_and_a_cursor_are_copy() {
    fn is_copy<T>(_: T)
    where
        T: Copy,
    {
    }
    let mut store = CountingStore::default();
    let table = written(&mut store, &shape(&[CellKind::Number]), 1);
    let row = store.read(&table);
    is_copy(row);
    is_copy(row.column(0.into()));
}
/// Owned and direct filled reads need no allocation.
fn reading_n_cells_allocates_nothing(blocks: fn() -> u64) {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Span, CellKind::Flag]);
    for count in [1000, 100_000] {
        let col: Vec<_> = (0..ord(count)).map(|row| u64::from(row).into()).collect();
        let filled =
            fill(&mut store, &schema, &[col.clone(), col.clone(), col]).expect("valid direct fill");
        let owned = written(&mut store, &schema, count);
        for table in [&owned, &filled] {
            let before = blocks();
            let read = store.read(table);
            for column in 0_u32..3 {
                let cursor = read.column(column.into());
                for row in 0..ord(count) {
                    let expected = CellWord::from(u64::from(row));
                    assert_eq!(read.cell(row.into(), column.into()), expected, "scalar");
                    assert_eq!(cursor.at(row.into()), expected, "cursor");
                }
            }
            assert_eq!(blocks(), before, "no read allocations at {count}");
        }
    }
}
/// Cloning adds only a reference.
fn a_cloned_table_shares_its_cells(blocks: fn() -> u64) {
    let mut store = CountingStore::default();
    let table = written(&mut store, &shape(&[CellKind::Number]), 100_000);
    let before = blocks();
    let clone = Rc::clone(&table);
    assert_eq!(blocks(), before, "clone allocations");
    store.release(table);
    assert_eq!(
        store.read(&clone).cell(99999.into(), 0.into()),
        99999.into(),
        "surviving row"
    );
}
/// Count allocations in the transfer and validation windows independently.
fn a_fill_reuses_its_spare(blocks: fn() -> u64) {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Span, CellKind::Flag]);
    let mut metadata = None;
    for count in [1000, 4000] {
        let col = vec![7.into(); count];
        let first =
            fill(&mut store, &schema, &[col.clone(), col.clone(), col]).expect("valid warm fill");
        let buffers = [first.payload(0), first.payload(1), first.payload(2)];
        store.release(first);
        let mut writer = store.write_filled(&schema, count.into());
        let before = blocks();
        for _ in 0_i32..3_i32 {
            let mut cells = TableFill::take(&mut writer);
            assert!(
                buffers.contains(&(cells.as_ptr(), cells.capacity())),
                "same payload allocation"
            );
            cells.resize(count, 7.into());
            TableFill::column(&mut writer, cells);
        }
        assert_eq!(blocks(), before, "take/submit warm payload");
        let metadata_start = blocks();
        let table = store.filled(writer).expect("valid fill");
        let delta = blocks() - metadata_start;
        if let Some(small) = metadata {
            assert_eq!(delta, small, "metadata allocations independent of rows");
        }
        metadata = Some(delta);
        assert!(delta <= 5, "per-table metadata bounded by width");
        store.release(table);
    }
}
/// One gather, distinct and release allocate per set.
fn set_calls_allocate_per_set_not_per_cell(blocks: fn() -> u64) {
    let mut measured = None;
    for count in [1000, 4000, 100_000] {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        let table = written(&mut store, &schema, count);
        let selection: Vec<_> = (0..ord(count)).map(RowNumber::from).collect();
        let mut pass = || {
            let mut writer = store.write(&schema, count.into());
            writer.gather(&store.read(&table), &selection, &[0.into()]);
            let out = store.distinct(writer.finish());
            store.release(out);
        };
        pass();
        let before = blocks();
        pass();
        let delta = blocks() - before;
        if let Some(previous) = measured {
            assert_eq!(previous, delta, "constant allocations at {count}");
        }
        measured = Some(delta);
    }
}
/// Gather uses one cursor per requested column and preserves selection order.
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
/// Append reads only cursor cells.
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
/// Matching replaces earlier output.
fn matching_lists_the_rows_of_one_key() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = rows(&mut store, &schema, &[&[9], &[3], &[9]]);
    let mut hits = vec![9.into()];
    store.read(&table).matching(0.into(), 9.into(), &mut hits);
    assert_eq!(hits, [0, 2].map(RowNumber::from), "ordinals replaced");
}
/// The posting stored on first use remains borrowed on subsequent queries.
fn rows_of_borrows_the_rows_of_one_key(blocks: fn() -> u64) {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = rows(&mut store, &schema, &[&[9], &[3], &[9]]);
    let read = store.read(&table);
    let first = read.rows_of(0.into(), 9.into()).0;
    assert_eq!(first, [0, 2].map(RowNumber::from), "matching ordinals");
    let before = blocks();
    assert!(
        std::ptr::eq(first, read.rows_of(0.into(), 9.into()).0),
        "same posting list"
    );
    assert!(read.rows_of(0.into(), 1.into()).0.is_empty(), "missing key");
    assert_eq!(blocks(), before, "warm lookup");
}
/// Find short circuits only after the secondary predicate hits.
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
/// A prefix writer takes complete computed columns by ownership.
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
/// A worker's pool lends a warm constant tail without allocating.
fn constant_extend_reuses_room(blocks: fn() -> u64) {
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
/// Prepared shapes share all column metadata.
fn prepare_allocates_the_same_for_two_and_two_hundred_columns(blocks: fn() -> u64) {
    let mut store = CountingStore::default();
    for width in [2, 200] {
        let schema = shape(&vec![CellKind::Number; width]);
        let before = blocks();
        let prepared = store.prepare(&schema);
        assert_eq!(blocks(), before, "reference-only prepare");
        assert!(
            std::ptr::eq(
                table_schema::columns(&schema),
                table_schema::columns(&prepared)
            ),
            "shared metadata"
        );
    }
}
/// Rows and cursor words agree with written values after namespace translation.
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
/// Post-fill binding installs the live dictionary including own ids.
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
    store.bind_words(&fact, dictionary);
    assert_rows(
        &store.read(&store.bound(&fact)),
        &[&[11, 5], &[77, 7], &[88, 9], &[999, u64::MAX]],
    );
}
/// Check dimension errors before installing a snapshot.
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
/// Mixed asks contribute to one threshold per column.
fn a_filled_node_or_symbol_column_is_translated_once(blocks: fn() -> u64) {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Node, CellKind::Symbol, CellKind::Symbol]);
    let fact = fill(
        &mut store,
        &schema,
        &[
            vec![((1_u64 << 32_i32) | 7).into(); 128],
            vec![0.into(); 128],
            vec![1.into(); 128],
        ],
    )
    .expect("valid fill");
    store.bind_words(&fact, dictionary);
    let row = store.read(&fact);
    for (column, expected) in [(0, 7), (1, 11)] {
        let before = blocks();
        for _ in 0_i32..15_i32 {
            assert_eq!(
                row.cell(0.into(), column.into()),
                expected.into(),
                "uncached translation"
            );
        }
        assert_eq!(blocks(), before, "below scalar threshold");
        assert!(!fact.translated(slot_usize(column)), "not yet installed");
        assert_eq!(
            row.cell(1.into(), column.into()),
            expected.into(),
            "threshold read"
        );
        assert_eq!(blocks(), before + 1, "one translation buffer");
        for index in 0..128 {
            assert_eq!(
                row.column(column.into()).at(index.into()),
                expected.into(),
                "cached cursor"
            );
        }
        assert_eq!(blocks(), before + 1, "one installation");
    }
    assert!(!fact.translated(2), "unread column remains raw");
    let before = blocks();
    for _ in 0_i32..15_i32 {
        let _value = row.cell(0.into(), 2.into());
    }
    for _ in 0_i32..16_i32 {
        let _cursor = row.column(2.into());
    }
    assert_eq!(blocks(), before, "31 mixed asks before cursor threshold");
    let _cursor = row.column(2.into());
    assert_eq!(blocks(), before + 1, "cursor threshold uses shared count");
}
/// Convert a known fixture ordinal to a pointer index.
fn slot_usize(count: u32) -> usize {
    usize::try_from(count).expect("fits fixture")
}
/// A source mapper with independently assigned destination ids.
#[derive(Default)]
struct Numbers {
    files: usize,
    words: usize,
}
impl CarryNumbers for Numbers {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        self.files += 1;
        match u64::from(file) {
            0..=9 => Ok((u64::from(file) + 2).into()),
            _ => Err(TableError::UnboundFile { file }),
        }
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        self.words += 1;
        match u64::from(word) {
            0..=9 => Ok((u64::from(word) + 4).into()),
            17 => Err(TableError::MissingPublicNull),
            _ => Err(TableError::UnboundWord { word }),
        }
    }
}
/// A handover borrows a new source dictionary on every pack and retains its destination dictionary.
struct NamedNumbers<'a> {
    /// Source file paths in local ordinal order.
    paths: &'a [&'static str],
    /// Source symbol spellings in local ordinal order.
    spellings: &'a [&'static str],
    /// Paths already admitted in destination order.
    files: &'a mut Vec<&'static str>,
    /// Symbols already admitted in destination order.
    words: &'a mut Vec<&'static str>,
}

impl NamedNumbers<'_> {
    /// Resolve the source ordinal by name and reuse the first destination id.
    fn intern(
        id: CellWord,
        source: &[&'static str],
        destination: &mut Vec<&'static str>,
    ) -> Option<CellWord> {
        let name = *source.get(usize::try_from(u64::from(id)).ok()?)?;
        let ordinal = destination
            .iter()
            .position(|&entry| entry == name)
            .unwrap_or_else(|| {
                let ordinal = destination.len();
                destination.push(name);
                ordinal
            });
        Some(u64::try_from(ordinal).ok()?.into())
    }
}
impl CarryNumbers for NamedNumbers<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        Self::intern(file, self.paths, self.files).ok_or(TableError::UnboundFile { file })
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        Self::intern(word, self.spellings, self.words).ok_or(TableError::UnboundWord { word })
    }
}

/// Different source ids for the same path or spelling retain one destination id across packs.
fn repeated_paths_and_spellings_share_destination_ids(store: &mut CountingStore) {
    let schema = shape(&[CellKind::File, CellKind::Symbol]);
    let retained = [0, 1].map(ColumnNumber::from);
    let mut files = vec!["already.rs"];
    let mut words = vec!["existing"];
    for (paths, spellings, ids) in [
        (["new.rs", "already.rs"], ["fresh", "existing"], [0_u64, 1]),
        (["already.rs", "new.rs"], ["existing", "fresh"], [1, 0]),
    ] {
        let [new, existing] = ids;
        let source = rows(store, &schema, &[&[new, new], &[existing, existing]]);
        let packed = store
            .pack(
                &source,
                existing.into(),
                &retained,
                &mut NamedNumbers {
                    paths: &paths,
                    spellings: &spellings,
                    files: &mut files,
                    words: &mut words,
                },
            )
            .expect("pack with this source dictionary");
        assert_rows(&packed, &[&[1, 1], &[0, 0]]);
        assert_eq!(
            files,
            ["already.rs", "new.rs"],
            "one id for each destination path"
        );
        assert_eq!(
            words,
            ["existing", "fresh"],
            "one id for each destination spelling"
        );
    }
}
/// Exercise retained columns, source namespaces, absent and error propagation.
fn a_packed_table_reads_as_its_table(blocks: fn() -> u64) {
    fn send_sync_static<T>(_: &T)
    where
        T: Send + Sync + 'static,
    {
    }
    let mut store = CountingStore::default();
    let schema = shape(&[
        CellKind::File,
        CellKind::Node,
        CellKind::Symbol,
        CellKind::Number,
    ]);
    let table = rows(
        &mut store,
        &schema,
        &[&[1, 7, 3, 18], &[2, u64::MAX, u64::MAX, 15]],
    );
    let mut map = Numbers::default();
    let packed = store
        .pack(
            &table,
            1.into(),
            &[0, 1, 2].map(ColumnNumber::from),
            &mut map,
        )
        .expect("carry mapped");
    send_sync_static(&packed);
    assert_rows(
        &packed,
        &[
            &[3, (3_u64 << 32_i32) | 7, 7, u64::MAX],
            &[4, u64::MAX, u64::MAX, u64::MAX],
        ],
    );
    assert_eq!(
        (map.files, map.words),
        (2, 1),
        "home once, away once, raw null unchanged"
    );
    let empty = written(&mut store, &schema, 0);
    let _empty = store
        .pack(&empty, 1.into(), &[], &mut map)
        .expect("empty carry");
    assert_eq!(map.files, 3, "empty carry visits home");
    for (kind, raw, err) in [
        (
            CellKind::Node,
            1_u64 << 35_i32,
            TableError::UnboundNode {
                node: (1_u64 << 35_i32).into(),
            },
        ),
        (CellKind::Symbol, 17, TableError::MissingPublicNull),
        (
            CellKind::Symbol,
            33,
            TableError::UnboundWord { word: 33.into() },
        ),
        (
            CellKind::File,
            17,
            TableError::UnboundFile { file: 17.into() },
        ),
    ] {
        let source = rows(&mut store, &shape(&[kind]), &[&[raw]]);
        assert_eq!(
            store
                .pack(&source, 0.into(), &[0.into()], &mut map)
                .expect_err("mapper refuses"),
            err,
            "first refusal"
        );
    }
    repeated_paths_and_spellings_share_destination_ids(&mut store);
    let mut sample = None;
    for count in [1000, 4000] {
        let source = written(&mut store, &shape(&[CellKind::Number; 2]), count);
        let before = blocks();
        let partial = store
            .pack(&source, 1.into(), &[1.into()], &mut map)
            .expect("partial carry");
        let delta = blocks() - before;
        assert_eq!(
            partial.cell(3.into(), 0.into()),
            u64::MAX.into(),
            "absent first slot"
        );
        assert_eq!(
            partial.cell(3.into(), 1.into()),
            3.into(),
            "second remains present"
        );
        if let Some(small) = sample {
            assert_eq!(delta, small, "per-column allocations");
        }
        sample = Some(delta);
    }
}
/// Remap only identifier-bearing words on receipt.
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
/// Create one real packed piece from a sample.
fn piece(
    store: &mut CountingStore,
    schema: &Shape,
    home: u64,
    sample: &[&[u64]],
) -> <CountingStore as Tables>::Packed {
    let table = rows(store, schema, sample);
    let kept: Vec<_> = (0..ord(table_schema::columns(schema).len()))
        .map(ColumnNumber::from)
        .collect();
    store
        .pack(&table, home.into(), &kept, &mut Numbers::default())
        .expect("fixture carry")
}
/// Compare per-piece overhead in an isolated measurement window before reading.
fn a_population_reads_its_pieces_in_file_order() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let first = piece(&mut store, &schema, 0, &[&[7], &[5]]);
    let second = piece(&mut store, &schema, 1, &[&[11]]);
    let pop = store
        .population(&schema, &[&first, &second])
        .expect("consistent pieces");
    assert_rows(&store.read(&pop), &[&[7], &[5], &[11]]);
    let other = shape(&[CellKind::Flag]);
    let wrong = piece(&mut store, &other, 1, &[]);
    assert_eq!(
        store
            .population(&schema, &[&wrong, &first])
            .expect_err("provider conflict"),
        TableError::ProviderShapesDiffer {
            existing: other.clone(),
            incoming: schema.clone()
        },
        "precedence includes empty first"
    );
    assert_eq!(
        store
            .population(&schema, &[&wrong])
            .expect_err("step mismatch"),
        TableError::ShapesDiffer,
        "agreeing provider"
    );
    let zero = store.population(&schema, &[]).expect("empty population");
    assert_eq!(
        usize::from(store.read(&zero).width()),
        1,
        "zero pieces retain prepared width"
    );
    assert_eq!(
        sum_rows(usize::MAX, 1),
        Err(TableError::TooManyRows),
        "checked total"
    );
    #[cfg(target_pointer_width = "64")]
    assert_eq!(
        sum_rows(usize::try_from(u32::MAX).expect("wide address space"), 1),
        Ok(1_usize << 32_i32),
        "larger than posting ordinal"
    );
    let mut baseline = None;
    for count in [1000, 100_000] {
        let source = written(&mut store, &schema, count);
        let block = store
            .pack(&source, 1.into(), &[0.into()], &mut Numbers::default())
            .expect("carry");
        let before = dhat::HeapStats::get();
        let population = store
            .population(&schema, &[&block, &block])
            .expect("shared pieces");
        let after = dhat::HeapStats::get();
        let allocation = (
            after.total_blocks - before.total_blocks,
            after.total_bytes - before.total_bytes,
        );
        if let Some(small) = baseline {
            assert_eq!(allocation, small, "fixed-piece allocation bytes and blocks");
        }
        baseline = Some(allocation);
        assert_eq!(
            usize::from(store.read(&population).rows()),
            2 * count,
            "population length"
        );
    }
}
/// File reach selects matching pieces in order, including disjoint repeated homes.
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
/// A boxed answer owns both payload and typed coordinates.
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
/// The retained constructor ignores pooled room and reserves exact space.
fn a_retained_table_reads_as_written(blocks: fn() -> u64) {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    let big = written(&mut store, &schema, 10000);
    store.release(big);
    let before = blocks();
    let mut writer = store.write_retained(&schema, 37.into());
    let delta = blocks() - before;
    assert_eq!(delta, 3, "outer column array and one allocation per column");
    writer.row(&[1.into(), 2.into()]);
    let kept = writer.finish();
    assert_eq!(
        (kept.payload(0).1, kept.payload(1).1),
        (37, 37),
        "uses requested room"
    );
    assert_rows(&store.read(&kept), &[&[1, 2]]);
}
/// Each worker constructs and releases its own tables on its thread.
fn worker_handles_keep_separate_tables() {
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|threads| {
        let _first = threads.spawn(|| {
            let mut store = Factory.worker(WorkerShare(1.into()));
            let table = written(&mut store, &shape(&[CellKind::Number]), 1);
            let _ready = barrier.wait();
            store.release(table);
            let _released = barrier.wait();
        });
        let _second = threads.spawn(|| {
            let mut store = Factory.worker(WorkerShare(4.into()));
            let table = rows(&mut store, &shape(&[CellKind::Number]), &[&[83]]);
            let _ready = barrier.wait();
            let _released = barrier.wait();
            assert_rows(&store.read(&table), &[&[83]]);
        });
    });
}
/// A recursive consumer owns its iterator while mutating the store.
fn keys_survive_one_batched_probe(blocks: fn() -> u64) {
    fn probe(
        store: &mut CountingStore,
        mut keys: impl Iterator<Item = CellWord>,
        result: &mut Vec<CellWord>,
    ) {
        if let Some(key) = keys.next() {
            let temp = written(store, &shape(&[CellKind::Number]), 1);
            store.release(temp);
            result.push(key);
            probe(store, keys, result);
        }
    }
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    for data in [
        &[&[3, 73][..], &[1, 7], &[3, 17], &[2, 82]][..],
        &[&[3, 99][..], &[1, 73], &[2, 4]],
    ] {
        let table = rows(&mut store, &schema, data);
        let keys = store.each_key(&table, 0.into());
        assert_eq!(keys.len(), 3, "sorted distinct cardinality");
        let mut clone = keys.clone();
        assert_eq!(clone.next(), Some(1.into()), "independent first");
        assert_eq!(keys.len(), 3, "original cursor unchanged");
        let mut result = Vec::new();
        probe(&mut store, keys, &mut result);
        assert_eq!(result, numbers(&[1, 2, 3]), "recursive probe order");
        drop(clone);
        let before = blocks();
        let warm = store.each_key(&table, 0.into());
        assert_eq!(blocks(), before, "warm backing reused");
        drop(warm);
    }
}
/// Equality compares boundaries, values, shape and original home.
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
/// Logical cell charge is independent of payload materialization.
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
/// Fact reads never cross the owned boundary.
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
/// Validate in provider order before admitting the first eligible symbol snapshot.
fn validated_slot_binds_once(blocks: fn() -> u64) {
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
/// Run cases serially so allocation windows contain only the operation under test.
pub(crate) fn run(allocations: Option<fn() -> u64>) {
    the_cell_at_a_column_is_the_value_there();
    a_repeated_row_is_kept_once_the_first_in_place();
    rows_without_repeats_are_kept_as_they_are();
    a_reader_and_a_cursor_are_copy();
    gather_appends_rows_by_cursor();
    append_adds_every_row_of_a_reader();
    matching_lists_the_rows_of_one_key();
    find_stops_at_the_first_hit();
    a_writer_carries_columns_then_takes_whole_columns();
    file_columns_match_owned_cells_in_the_executor_namespace();
    a_filled_symbol_cell_reads_as_its_run_word();
    a_fill_of_the_wrong_shape_is_refused();
    renumber_maps_file_and_symbol_cells();
    a_key_reads_only_its_files_pieces();
    answers_read_as_the_located_table();
    worker_handles_keep_separate_tables();
    population_equality_compares_piece_content();
    retention_charge_saturates();
    fact_reads_stay_borrowed();
    if let Some(blocks) = allocations {
        reading_n_cells_allocates_nothing(blocks);
        a_cloned_table_shares_its_cells(blocks);
        a_fill_reuses_its_spare(blocks);
        set_calls_allocate_per_set_not_per_cell(blocks);
        rows_of_borrows_the_rows_of_one_key(blocks);
        constant_extend_reuses_room(blocks);
        prepare_allocates_the_same_for_two_and_two_hundred_columns(blocks);
        a_filled_node_or_symbol_column_is_translated_once(blocks);
        a_packed_table_reads_as_its_table(blocks);
        a_population_reads_its_pieces_in_file_order();
        a_retained_table_reads_as_written(blocks);
        keys_survive_one_batched_probe(blocks);
        validated_slot_binds_once(blocks);
    }
}
