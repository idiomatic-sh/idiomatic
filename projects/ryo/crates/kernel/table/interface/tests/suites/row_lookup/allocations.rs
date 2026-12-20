//! Count allocations on the complete warmed build, including key preparation by the builder.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_table::row_lookup::interface::RowLookupServicePort as _;
use ryo_table::row_lookup::types::{IndexKey, IndexSpare};
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::RowNumber;
use std::hint;
use std::io::Write;

/// Measure cold construction and warm reuse for dense and sparse keys.
fn check_a_warm_index_build_allocates_nothing() {
    let _profile = Profiler::builder().testing().build();
    let before_construction = HeapStats::get();

    let constructed = ryo_table::factory::new(
        Off,
        ryo_table::row_key::factory::new(Off),
        ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
    )
    .row_lookup();
    let after_construction = HeapStats::get();
    assert_eq!(
        size_of_val(&constructed),
        size_of::<IndexSpare>(),
        "Off adds no worker state"
    );
    assert_eq!(
        after_construction.total_blocks, before_construction.total_blocks,
        "constructing the service allocates nothing"
    );
    for base in [0, 1_u64 << 40_u32] {
        let source = (0_u32..64).map(|row| IndexKey::from(base + u64::from(row % 63)));
        // Both builds allocate the same postings. Only a generated cold input
        // needs a new key buffer, sized exactly for this sequence.
        let [owned_cold, generated_cold] = [true, false].map(|owns_buffer| {
            let mut indexes = ryo_table::row_lookup::factory::new(Off, IndexSpare::default());
            let supplied = owns_buffer.then(|| source.clone().collect::<Vec<_>>());
            let before = HeapStats::get();
            let index = if let Some(keys) = supplied {
                indexes.build(keys.into_iter())
            } else {
                indexes.build(source.clone())
            };
            let after = HeapStats::get();
            assert_eq!(
                indexes.get(&index, base.into()).0,
                [0, 63].map(RowNumber::from)
            );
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
        let mut indexes = ryo_table::row_lookup::factory::new(Off, IndexSpare::default());
        let finished = indexes.build(source.clone());
        let _retained_after_finished = indexes.give_back(finished);
        for owned in [false, true] {
            let supplied = owned.then(|| source.clone().collect::<Vec<_>>());
            let before = HeapStats::get();
            let index = if let Some(keys) = supplied.as_ref() {
                indexes.build(hint::black_box(keys.as_slice()).iter().copied())
            } else {
                indexes.build(hint::black_box(source.clone()))
            };
            let after = HeapStats::get();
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
            assert_eq!(
                indexes.get(&index, base.into()).0,
                [0, 63].map(RowNumber::from)
            );
            let _retained_after_index = indexes.give_back(index);
            drop(hint::black_box(supplied));
        }
    }
}

/// Heap allocation metrics captured over one isolated cold index build.
struct PostingsDelta {
    /// Peak live heap bytes allocated during the build window.
    max_bytes: usize,
    /// Total heap bytes allocated during the build window.
    total_bytes: u64,
    /// Total heap blocks allocated during the build window.
    total_blocks: u64,
}

/// Measure one cold `RowLookupServicePort::build` + lookup + `give_back` + drop for `keys`, proving zero leak.
fn measure_postings_build(
    keys: &[IndexKey],
    probe_key: IndexKey,
    expected_hits: usize,
) -> PostingsDelta {
    let before = HeapStats::get();
    let (mid_max, mid_bytes, mid_blocks) = {
        let mut indexes = ryo_table::row_lookup::factory::new(Off, IndexSpare::default());
        let index = indexes.build(hint::black_box(keys).iter().copied());
        let built = HeapStats::get();
        assert_eq!(
            indexes.get(&index, probe_key).0.len(),
            expected_hits,
            "postings lookup must return exact hit count for probe key"
        );
        let _retained_after_index = indexes.give_back(index);
        (
            built.max_bytes,
            built.total_bytes - before.total_bytes,
            built.total_blocks - before.total_blocks,
        )
    };
    let after_drop = HeapStats::get();
    assert_eq!(
        after_drop.curr_bytes, before.curr_bytes,
        "dropping IndexSpare after give_back must leak zero bytes: before={} after={}",
        before.curr_bytes, after_drop.curr_bytes
    );
    PostingsDelta {
        max_bytes: mid_max,
        total_bytes: mid_bytes,
        total_blocks: mid_blocks,
    }
}

/// Verify warm rebuild on a reused `IndexSpare` retains zero leaked bytes and allocates nothing for dense keys.
fn assert_warm_no_leak(keys: &[IndexKey], expect_zero_warm_blocks: bool) {
    let mut indexes = ryo_table::row_lookup::factory::new(Off, IndexSpare::default());
    let finished = indexes.build(keys.iter().copied());
    let _retained_after_finished = indexes.give_back(finished);
    let before = HeapStats::get();
    let rebuilt = indexes.build(hint::black_box(keys).iter().copied());
    let during = HeapStats::get();
    let _retained_after_rebuilt = indexes.give_back(rebuilt);
    let after = HeapStats::get();
    if expect_zero_warm_blocks {
        assert_eq!(
            during.total_blocks, before.total_blocks,
            "warm dense postings rebuild must allocate zero blocks"
        );
    }
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "warm postings rebuild + give_back must leak zero bytes: before={} after={}",
        before.curr_bytes, after.curr_bytes
    );
}

/// One adversarial key distribution (`keys`, `probe_key`, `expected_hits`).
type PostingsCase = (Vec<IndexKey>, IndexKey, usize);

/// Offset-dense clustered keys with periodic NULL (`u64::MAX`) sentinels.
fn build_clustered_nullable(count: usize) -> PostingsCase {
    let base = 1_u64 << 40_u32;
    let mut keys = Vec::with_capacity(count);
    let mut null_hits = 0_usize;
    for idx in 0..count {
        if idx % 17 == 0 {
            keys.push(IndexKey::from(u64::MAX));
            null_hits += 1;
        } else {
            let offset = u64::try_from(idx % 4096).expect("offset fits");
            keys.push(IndexKey::from(base + offset));
        }
    }
    (keys, IndexKey::from(u64::MAX), null_hits)
}

/// Dense heavily skewed keys (90% constant key 42, 10% spread across `0..count`).
fn build_dense_skewed(count: usize) -> PostingsCase {
    let mut keys = Vec::with_capacity(count);
    let mut hot_hits = 0_usize;
    for idx in 0..count {
        let val = if idx % 10 == 0 {
            u64::try_from(idx).expect("idx fits")
        } else {
            42_u64
        };
        if val == 42_u64 {
            hot_hits += 1;
        }
        keys.push(IndexKey::from(val));
    }
    (keys, IndexKey::from(42_u64), hot_hits)
}

/// Sparse high-bit skewed keys (50% constant high-bit key, 50% distinct upper-32-bit keys).
fn build_sparse_skewed(count: usize) -> PostingsCase {
    let hot = (1_u64 << 50_u32) | 7_u64;
    let mut keys = Vec::with_capacity(count);
    let mut hot_hits = 0_usize;
    for idx in 0..count {
        let val = if idx % 2 == 0 {
            hot_hits += 1;
            hot
        } else {
            (u64::try_from(idx).expect("idx fits") << 33_u32) | 7_u64
        };
        keys.push(IndexKey::from(val));
    }
    (keys, IndexKey::from(hot), hot_hits)
}

/// One named scaling benchmark entry for `row_lookup::postings`.
type CaseEntry = (&'static str, fn(usize) -> PostingsCase, bool);

/// Proves bounded O(N) peak/total heap allocation scaling, exact flat-CSR block count stability
/// for dense keys, and zero scratch leak across dense-clustered, dense-skewed, and sparse-high-bit
/// `row_lookup::postings` builds (`N = 5_000` vs `4N = 20_000`).
fn check_dense_and_sparse_postings_scale_linearly_n_vs_4n() {
    let small_n = 5_000_usize;
    let quad_n = 20_000_usize;
    let cases: [CaseEntry; 3] = [
        ("dense_clustered_nullable", build_clustered_nullable, true),
        ("dense_skewed", build_dense_skewed, true),
        ("sparse_skewed_high_bits", build_sparse_skewed, false),
    ];

    let warm_profile = Profiler::builder().testing().build();
    for (_, generator, is_dense) in cases {
        for count in [small_n, quad_n] {
            let (keys, _, _) = generator(count);
            assert_warm_no_leak(&keys, is_dense);
        }
    }
    assert_eq!(HeapStats::get().curr_bytes, 0, "all warm indexes released");
    drop(warm_profile);

    // Give each cold build an independent peak, excluding the input keys.
    for (label, generator, is_dense) in cases {
        let (small_keys, small_probe, small_hits) = generator(small_n);
        let (quad_keys, quad_probe, quad_hits) = generator(quad_n);

        let small_profile = Profiler::builder().testing().build();
        let small = measure_postings_build(&small_keys, small_probe, small_hits);
        drop(small_profile);
        let quad_profile = Profiler::builder().testing().build();
        let quad = measure_postings_build(&quad_keys, quad_probe, quad_hits);
        drop(quad_profile);

        assert!(
            small.max_bytes > 0 && small.total_bytes > 0 && small.total_blocks > 0,
            "{label}: expected measurable cold allocations at N={small_n}"
        );
        if is_dense {
            assert_eq!(
                small.total_blocks, quad.total_blocks,
                "{label}: flat CSR dense path must keep a constant block count from N={small_n} ({}) to 4N={quad_n} ({})",
                small.total_blocks, quad.total_blocks
            );
            assert!(
                quad.total_blocks <= 6,
                "{label}: flat CSR dense path must not spill to a resizing hash map (blocks={})",
                quad.total_blocks
            );
        }
        assert!(
            quad.max_bytes <= small.max_bytes * 6,
            "{label}: max_bytes grew super-linearly from N={small_n} ({}) to 4N={quad_n} ({})",
            small.max_bytes,
            quad.max_bytes
        );
        assert!(
            quad.total_bytes <= small.total_bytes * 6,
            "{label}: total_bytes grew super-linearly from N={small_n} ({}) to 4N={quad_n} ({})",
            small.total_bytes,
            quad.total_bytes
        );
        assert!(
            quad.total_blocks <= small.total_blocks * 6,
            "{label}: total_blocks grew super-linearly from N={small_n} ({}) to 4N={quad_n} ({})",
            small.total_blocks,
            quad.total_blocks
        );

        let max_pct = quad.max_bytes.saturating_mul(100) / small.max_bytes;
        let bytes_pct = quad.total_bytes.saturating_mul(100) / small.total_bytes;
        let blocks_pct = quad.total_blocks.saturating_mul(100) / small.total_blocks;
        Write::write_fmt(
            &mut std::io::stderr().lock(),
            format_args!(
                "row_lookup {label} N={small_n}->4N={quad_n}: max_bytes {} -> {} ({}.{:02}x), total_bytes {} -> {} ({}.{:02}x), blocks {} -> {} ({}.{:02}x)\n",
                small.max_bytes,
                quad.max_bytes,
                max_pct / 100,
                max_pct % 100,
                small.total_bytes,
                quad.total_bytes,
                bytes_pct / 100,
                bytes_pct % 100,
                small.total_blocks,
                quad.total_blocks,
                blocks_pct / 100,
                blocks_pct % 100,
            ),
        )
        .expect("write scaling report");
    }
}

ryo_replay::allocation_cases! {
    fn a_warm_index_build_allocates_nothing() {
        check_a_warm_index_build_allocates_nothing();
    }

    fn dense_and_sparse_postings_scale_linearly_n_vs_4n() {
        check_dense_and_sparse_postings_scale_linearly_n_vs_4n();
    }
}
