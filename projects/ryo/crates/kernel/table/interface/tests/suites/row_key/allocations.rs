//! Count allocations and bytes while constructing one retained row key.

use dhat::{HeapStats, Profiler};
use ryo_table::row_key::types::InlineKey;
use ryo_table::table::types::CellWord;
use std::borrow::Borrow as _;
use std::hint;
use std::io::{self, Write as _};

/// Check both the largest inline key and the first heap-backed key.
fn check_allocation_at_the_inline_boundary() {
    let mut stdout = io::stdout().lock();
    let _profile = Profiler::builder().testing().build();
    let row = [0, 1, 2, 3, 4].map(CellWord::from);
    for (width, expected_blocks, expected_bytes) in [(4, 0, 0), (5, 1, size_of_val(&row))] {
        let cells = &row[..width];
        let before = HeapStats::get();
        let key = InlineKey::from(hint::black_box(cells));
        let after = HeapStats::get();
        let blocks = after.total_blocks - before.total_blocks;
        let bytes = after.total_bytes - before.total_bytes;
        let retained: &[CellWord] = key.borrow();
        assert_eq!(retained, cells, "the key retains the input words");
        assert_eq!(blocks, expected_blocks, "allocations for {width} cells");
        assert_eq!(
            usize::try_from(bytes),
            Ok(expected_bytes),
            "bytes allocated for {width} cells"
        );
        drop(key);
        assert_eq!(
            HeapStats::get().curr_bytes,
            before.curr_bytes,
            "dropping key releases all retained bytes for {width} cells"
        );
        writeln!(
            stdout,
            "row_key/from_cells width={width} allocations={blocks} allocated-bytes={bytes}"
        )
        .expect("report allocation counts");
    }
    assert_eq!(crate::live_bytes(), 0, "all row keys released");
}

ryo_replay::allocation_cases! {
    fn allocation_at_the_inline_boundary() {
        check_allocation_at_the_inline_boundary();
    }
}
