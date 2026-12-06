//! Time schema sharing and word translation with Divan.

use super::workload::{self, word};
use divan::Bencher;
use ryo_table::table::service as table;
use ryo_table::{Half, NameText, Shape, WordRenumbering};
use std::hint::black_box;

/// Transfer the prepared column list into the shared shape.
pub(crate) fn shape_from(bencher: Bencher<'_, '_>, count: u32) {
    bencher
        .with_inputs(|| workload::columns(count))
        .bench_local_values(Shape::from);
}

/// Read the columns and find the last name in a schema of this width.
pub(crate) fn shape_columns(bencher: Bencher<'_, '_>, count: u32) {
    let shape = Shape::from(workload::columns(count));
    let last = (count - 1).to_string();
    bencher.bench_local(|| {
        let _observed = black_box(table::columns(&shape));
        black_box(table::column_number(
            &shape,
            NameText::from(black_box(last.as_str())),
        ))
    });
}

/// Share a prepared schema once per consumer.
pub(crate) fn shape_clone(bencher: Bencher<'_, '_>, count: u32) {
    let shape = Shape::from(workload::columns(count));
    bencher.bench_local(|| {
        for _ in 0..count {
            let _observed = black_box(shape.clone());
        }
    });
}

/// Reserve a mapping for each word and snapshot its prefix.
pub(crate) fn word_map_new(bencher: Bencher<'_, '_>, count: u32) {
    let prefix: Vec<Half> = (0..count).map(Half::from).collect();
    bencher.bench_local(|| {
        let mut reserved = table::reserved_words(word(u32::MAX));
        for ordinal in 0..count {
            table::reserve(&mut reserved, word(ordinal), word(ordinal + count));
        }
        table::word_map(WordRenumbering(&prefix), reserved)
    });
}

/// Add a contiguous file-owned suffix.
pub(crate) fn word_map_own(bencher: Bencher<'_, '_>, count: u32) {
    bencher
        .with_inputs(workload::empty_map)
        .bench_local_refs(|map| {
            for ordinal in 0..count {
                table::own(map, word(ordinal), word(ordinal + count));
            }
            let _observed = black_box(map);
        });
}

/// Translate each file id with its already prepared map.
pub(crate) fn word_map_run_word(bencher: Bencher<'_, '_>, count: u32) {
    let prefix: Vec<Half> = (0..count).rev().map(Half::from).collect();
    let map = table::word_map(
        WordRenumbering(&prefix),
        table::reserved_words(word(u32::MAX)),
    );
    bencher.bench_local(|| {
        for ordinal in 0..count {
            let _observed = black_box(table::run_word(&map, black_box(word(ordinal))));
        }
    });
}
