use crate::{ColumnIndex, IndexSpare};

#[test]
fn retained_buffers_obey_each_source_capacity_bound() {
    let mut held = IndexSpare::default();
    held.keep(Vec::with_capacity(1 << 20_u32));
    held.keep(Vec::with_capacity(1));
    assert_eq!(held.cells, 1 << 20_u32, "aggregate retained cells bounded");
    assert_eq!(held.buffers.len(), 1, "an excess buffer is discarded");
    let _full = held.buffer();
    held.keep(Vec::with_capacity((1 << 20_u32) + 1));
    assert_eq!(held.cells, 0, "individual oversized buffer is discarded");
    let make_map = |capacity| {
        let mut map = rustc_hash::FxHashMap::default();
        map.reserve(capacity);
        map
    };
    held.keep_map(make_map(4097));
    assert!(held.maps.is_empty(), "oversized map discarded");
    for _ in 0_u32..65 {
        held.keep_map(make_map(2));
    }
    assert_eq!(held.maps.len(), 64, "at most 64 maps retained");
    held.order = Vec::with_capacity(65_537);
    ColumnIndex::build(1.into(), |_| u64::MAX.into(), &mut held).give_back(&mut held);
    assert_eq!(
        held.order.capacity(),
        0,
        "oversized sorted scratch discarded"
    );
}
