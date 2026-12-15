//! Count allocations and bytes while constructing one retained row key.

use ryo_table::row_key::types::InlineKey;
use ryo_table::table::types::CellWord;
use std::borrow::Borrow as _;
use std::hint::black_box;
use std::io::{self, Write as _};

#[test]
fn allocation_at_the_inline_boundary() -> io::Result<()> {
    if !crate::isolated(concat!(
        module_path!(),
        "::allocation_at_the_inline_boundary"
    )) {
        return Ok(());
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let row = [0, 1, 2, 3, 4].map(CellWord::from);
    for (width, expected_blocks, expected_bytes) in [(4, 0, 0), (5, 1, size_of_val(&row))] {
        let cells = &row[..width];
        let before = dhat::HeapStats::get();
        let key = InlineKey::from(black_box(cells));
        let after = dhat::HeapStats::get();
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
            dhat::HeapStats::get().curr_bytes,
            before.curr_bytes,
            "dropping key releases all retained bytes for {width} cells"
        );
        writeln!(
            io::stdout().lock(),
            "row_key/from_cells width={width} allocations={blocks} allocated-bytes={bytes}"
        )?;
    }
    Ok(())
}
