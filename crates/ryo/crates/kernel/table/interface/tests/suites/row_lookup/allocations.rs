//! Count allocations on the complete warmed build, including key preparation by the builder.
use ryo_table::row_lookup::service::{get, give_back};
use ryo_table::{IndexKey, IndexSpare, RowNumber};
use std::hint::black_box;

#[test]
fn a_warm_index_build_allocates_nothing() {
    if !crate::isolated(concat!(
        module_path!(),
        "::a_warm_index_build_allocates_nothing"
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let before_construction = dhat::HeapStats::get();
    let indexes = ryo_table::IndexBuilder::new(instrumentation::Off);
    let after_construction = dhat::HeapStats::get();
    assert_eq!(size_of_val(&indexes), 0, "Off adds no worker state");
    assert_eq!(
        after_construction.total_blocks, before_construction.total_blocks,
        "constructing the service allocates nothing"
    );
    for base in [0, 1_u64 << 40_u32] {
        let source = (0_u32..64).map(|row| IndexKey::from(base + u64::from(row % 63)));
        // Both builds allocate the same postings. Only a generated cold input
        // needs a new key buffer, sized exactly for this sequence.
        let [owned_cold, generated_cold] = [true, false].map(|owns_buffer| {
            let mut fresh = IndexSpare::default();
            let supplied = owns_buffer.then(|| source.clone().collect::<Vec<_>>());
            let before = dhat::HeapStats::get();
            let index = if let Some(keys) = supplied {
                indexes.build(keys.into_iter(), &mut fresh)
            } else {
                indexes.build(source.clone(), &mut fresh)
            };
            let after = dhat::HeapStats::get();
            assert_eq!(get(&index, base.into()).0, [0, 63].map(RowNumber::from));
            (
                after.total_blocks - before.total_blocks,
                after.total_bytes - before.total_bytes,
            )
        });
        assert_eq!(generated_cold.0, owned_cold.0 + 1);
        assert_eq!(
            generated_cold.1 - owned_cold.1,
            u64::try_from(64 * size_of::<IndexKey>())
                .expect("test buffer size fits in allocation counter")
        );
        let mut spare = IndexSpare::default();
        give_back(indexes.build(source.clone(), &mut spare), &mut spare);
        for owned in [false, true] {
            let supplied = owned.then(|| source.clone().collect::<Vec<_>>());
            let before = dhat::HeapStats::get();
            let index = if let Some(keys) = supplied.as_ref() {
                indexes.build(black_box(keys.as_slice()).iter().copied(), &mut spare)
            } else {
                indexes.build(black_box(source.clone()), &mut spare)
            };
            let after = dhat::HeapStats::get();
            assert_eq!(after.total_blocks, before.total_blocks, "warm allocations");
            assert_eq!(
                after.total_bytes, before.total_bytes,
                "warm allocated bytes"
            );
            assert_eq!(
                after.curr_bytes, before.curr_bytes,
                "warm retained heap bytes must not leak: before={} after={}",
                before.curr_bytes, after.curr_bytes,
            );
            assert_eq!(get(&index, base.into()).0, [0, 63].map(RowNumber::from));
            give_back(index, &mut spare);
            drop(black_box(supplied));
        }
    }
}
