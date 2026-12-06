//! Time index construction, borrowed lookups, and buffer return with Divan.

use super::workload;
use divan::Bencher;
use ryo_table::row_lookup::service as row_lookup;
use ryo_table::{IndexKey, IndexSpare, RowCount};
use std::hint::black_box;

/// Build from a row callback and from a prepared batch of keys in the holder's spare.
pub(crate) fn column_index_build(bencher: Bencher<'_, '_>, count: u32) {
    let mut spare = IndexSpare::default();
    let rows = RowCount::from((0..count).len());
    bencher.bench_local(|| {
        let index = row_lookup::build(rows, workload::ordinal_key, &mut spare);
        row_lookup::give_back(black_box(index), &mut spare);
        let mut keys = row_lookup::take_keys(&mut spare);
        keys.extend((0..count).map(workload::adjacent_key));
        let batched = row_lookup::from_keys(rows, keys, &mut spare);
        row_lookup::give_back(black_box(batched), &mut spare);
    });
}

/// Borrow the matching rows for every key and return the index buffers.
pub(crate) fn column_index_get(bencher: Bencher<'_, '_>, count: u32) {
    bencher
        .with_inputs(|| {
            let mut spare = IndexSpare::default();
            let index = row_lookup::build(
                RowCount::from((0..count).len()),
                workload::ordinal_key,
                &mut spare,
            );
            (index, spare)
        })
        .bench_local_values(|(index, mut spare)| {
            for ordinal in 0..count {
                let _observed =
                    black_box(row_lookup::get(&index, IndexKey::from(u64::from(ordinal))));
            }
            row_lookup::give_back(index, &mut spare);
        });
}
