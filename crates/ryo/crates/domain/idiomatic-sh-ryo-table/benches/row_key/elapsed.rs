//! Time the complete grouping-key operation with Divan.

use super::workload;
use divan::Bencher;
use rustc_hash::FxHasher;
use ryo_table::CellWord;
use ryo_table::row_key::service as row_key;
use std::borrow::Borrow as _;
use std::hash::{Hash as _, Hasher as _};
use std::hint::black_box;

/// Make, borrow, compare and hash a key for each row.
pub(crate) fn inline_key_of(bencher: Bencher<'_, '_>, count: u32) {
    let rows: Vec<_> = (0..count)
        .map(|ordinal| workload::cells([ordinal, ordinal + 1]))
        .collect();
    let reference = row_key::from_cells(&workload::cells([0, 1]));
    bencher.bench_local(|| {
        let mut hash = FxHasher::default();
        for row in &rows {
            let key = row_key::from_cells(black_box(row));
            let _: &[CellWord] = black_box(key.borrow());
            let _observed = black_box(key == reference);
            key.hash(&mut hash);
        }
        hash.finish()
    });
}
