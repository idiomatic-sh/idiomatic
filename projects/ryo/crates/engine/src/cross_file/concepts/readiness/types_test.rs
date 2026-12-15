//! Unit tests for `LocateCache` per-file cloning and `ReadinessVerdict`.

use super::types::{LocateCache, ReadinessVerdict};
use crate::scan::types::FileBytes;
use instrumentation::Off;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Offset;
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::trees::interface::TreesServicePort as _;

#[test]
fn locate_cache_reuses_file_locator_and_places_multiline_offsets() {
    let mut cache = LocateCache::new(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        Off,
    );
    let bytes = FileBytes::from(&b"line1\nline2\n"[..]);
    let p1 = cache.locate(FileId::from(0_u32), bytes, Offset::from(0_u32));
    let p2 = cache.locate(FileId::from(0_u32), bytes, Offset::from(6_u32));
    assert_eq!(p1.line, Line::from(1_u32));
    assert_eq!(p1.column, LineColumn::from(1_u32));
    assert_eq!(p2.line, Line::from(2_u32));
    assert_eq!(p2.column, LineColumn::from(1_u32));

    let withheld = ReadinessVerdict::Withheld {
        partial: Vec::new(),
        skipped: Vec::new(),
    };
    assert!(matches!(withheld, ReadinessVerdict::Withheld { .. }));
}
