//! Exercises fill behavior through the table ports.
use crate::blocks;
use crate::support::tables::builder::*;
use crate::support::tables::fake::{CountingStore, sum_rows};
use ryo_table::PackTables as _;
use ryo_table::{
    CellKind, ColumnRead as _, StoredRead as _, TableColumns as _, TableError, TableFill,
    Tables as _,
};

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
        let mut writer = store.write_filled(&schema);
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
            .pack(&source, 3.into(), vec![ryo_table::PackedColumn::Original])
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
        store.release(population);
        let after_release = dhat::HeapStats::get();
        assert_eq!(
            after_release.curr_bytes, before.curr_bytes,
            "releasing population must return retained heap bytes to baseline: before={} after_fill={} after_release={}",
            before.curr_bytes, after.curr_bytes, after_release.curr_bytes,
        );
    }
}

/// Convert a known fixture ordinal to a pointer index.
fn slot_usize(count: u32) -> usize {
    usize::try_from(count).expect("fits fixture")
}
