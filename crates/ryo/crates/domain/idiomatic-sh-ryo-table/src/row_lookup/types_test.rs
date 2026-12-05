use crate::{ColumnIndex, IndexSpare};

#[test]
fn retained_buffers_obey_each_source_capacity_bound() {
    let mut held = IndexSpare::default();
    held.keep(Vec::with_capacity(1 << 20_u32));
    held.keep(Vec::with_capacity(1));
    assert_eq!(
        held.buffer().capacity(),
        1 << 20_u32,
        "full buffer retained"
    );
    assert_eq!(held.buffer().capacity(), 0, "excess buffer discarded");
    held.keep(Vec::with_capacity((1 << 20_u32) + 1));
    assert_eq!(
        held.buffer().capacity(),
        0,
        "individual oversized buffer is discarded"
    );
    let make_map = |capacity| {
        let mut map = rustc_hash::FxHashMap::default();
        map.reserve(capacity);
        map
    };
    held.keep_map(make_map(4097));
    assert_eq!(held.map(0).capacity(), 0, "oversized map discarded");
    for _ in 0_u32..65 {
        held.keep_map(make_map(2));
    }
    for _ in 0_u32..64 {
        assert!(held.map(0).capacity() > 0, "fitting map retained");
    }
    assert_eq!(held.map(0).capacity(), 0, "excess map discarded");
    held.ordered().reserve(65_537);
    ColumnIndex::build(1.into(), |_| u64::MAX.into(), &mut held).give_back(&mut held);
    assert_eq!(
        held.ordered().capacity(),
        0,
        "oversized sorted scratch discarded"
    );
}
