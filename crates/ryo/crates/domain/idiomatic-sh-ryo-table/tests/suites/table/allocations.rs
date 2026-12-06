//! table allocations checks.
use crate::blocks;
use crate::support::tables::fake::input::*;
use crate::support::tables::fake::{CountingStore, LocalTable, sum_rows};
use ryo_table::table::service as table;
use ryo_table::{
    CarryNumbers, CellKind, CellWord, ColumnNumber, ColumnRead as _, RowNumber, StoredRead as _,
    TableError, TableFill, TableRead as _, TableWrite, Tables as _,
};
use std::cell::Cell;
use std::rc::Rc;

/// Cloning adds only a reference.
#[test]
fn a_cloned_table_shares_its_cells() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_cloned_table_shares_its_cells)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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
#[test]
fn a_fill_reuses_its_spare() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_fill_reuses_its_spare)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// Mixed asks contribute to one threshold per column.
#[test]
fn a_filled_node_or_symbol_column_is_translated_once() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_filled_node_or_symbol_column_is_translated_once)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// Exercise retained columns, source namespaces, absent and error propagation.
#[test]
fn a_packed_table_reads_as_its_table() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_packed_table_reads_as_its_table)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// Compare per-piece overhead in an isolated measurement window before reading.
#[test]
fn a_population_reads_its_pieces_in_file_order() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_population_reads_its_pieces_in_file_order)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// The retained constructor ignores pooled room and reserves exact space.
#[test]
fn a_retained_table_reads_as_written() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_retained_table_reads_as_written)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// A worker's pool lends a warm constant tail without allocating.
#[test]
fn constant_extend_reuses_room() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(constant_extend_reuses_room)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// A recursive consumer owns its iterator while mutating the store.
#[test]
fn keys_survive_one_batched_probe() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(keys_survive_one_batched_probe)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// Prepared shapes share all column metadata.
#[test]
fn prepare_allocates_the_same_for_two_and_two_hundred_columns() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(prepare_allocates_the_same_for_two_and_two_hundred_columns)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    for width in [2, 200] {
        let schema = shape(&vec![CellKind::Number; width]);
        let before = blocks();
        let prepared = store.prepare(&schema);
        assert_eq!(blocks(), before, "reference-only prepare");
        assert!(
            std::ptr::eq(table::columns(&schema), table::columns(&prepared)),
            "shared metadata"
        );
    }
}

/// Owned and direct filled reads need no allocation.
#[test]
fn reading_n_cells_allocates_nothing() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(reading_n_cells_allocates_nothing)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    assert_eq!(
        store.snapshot(),
        [0; 6],
        "start with fresh reader and writer counters"
    );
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

/// The posting stored on first use remains borrowed on subsequent queries.
#[test]
fn rows_of_borrows_the_rows_of_one_key() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(rows_of_borrows_the_rows_of_one_key)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// One gather, distinct and release allocate per set.
#[test]
fn set_calls_allocate_per_set_not_per_cell() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(set_calls_allocate_per_set_not_per_cell)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// Validate in provider order before admitting the first eligible symbol snapshot.
#[test]
fn validated_slot_binds_once() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(validated_slot_binds_once)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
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

/// Warm a pool with exactly the same shape and work before taking each delta.
#[test]
fn write_release_allocations_are_equal_at_n_and_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(write_release_allocations_are_equal_at_n_and_4n)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let calls = |count| {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        for _ in 0_i32..2_i32 {
            let table = written(&mut store, &schema, count);
            store.release(table);
        }
        let before = blocks();
        let table = written(&mut store, &schema, count);
        store.release(table);
        blocks() - before
    };
    let count = calls(1000);
    assert_eq!(count, calls(4000), "warm write/release at 4N");
    assert_eq!(count, calls(100_000), "warm write/release stress");
}

/// Verify that the process allocator observes one retained allocation.
#[test]
fn local_table_allocation_checks() {
    if !crate::isolated(concat!(module_path!(), "::local_table_allocation_checks")) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let before = blocks();
    let allocation = std::hint::black_box(Box::new(9_u64));
    assert_eq!(blocks(), before + 1);
    assert_eq!(*allocation, 9);
}

/// A handover borrows a new source dictionary on every pack and retains its destination dictionary.
pub(crate) struct NamedNumbers<'a> {
    /// Source file paths in local ordinal order.
    paths: &'a [&'static str],
    /// Source symbol spellings in local ordinal order.
    spellings: &'a [&'static str],
    /// Paths already admitted in destination order.
    pub(crate) files: &'a mut Vec<&'static str>,
    /// Symbols already admitted in destination order.
    pub(crate) words: &'a mut Vec<&'static str>,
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
pub(crate) fn repeated_paths_and_spellings_share_destination_ids(store: &mut CountingStore) {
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
/// Convert a known fixture ordinal to a pointer index.
pub(crate) fn slot_usize(count: u32) -> usize {
    usize::try_from(count).expect("fits fixture")
}
