use super::service::{retain_buffer, retain_map, take_buffer, take_map, take_order};
use crate::row_lookup::service as row_lookup;
use crate::{CellWord, IndexKey, IndexSpare, RowNumber};

#[test]
fn the_largest_supported_index_has_a_finite_last_ordinal() {
    let count = usize::try_from(u32::MAX).expect("supported index width");
    let mut rows = row_lookup::numbered_rows(std::iter::repeat_n((), count));
    assert_eq!(rows.len(), count);
    assert_eq!(rows.next_back(), Some(((), RowNumber::from(u32::MAX - 1))));
    assert_eq!(rows.next_back(), Some(((), RowNumber::from(u32::MAX - 2))));
    assert_eq!(rows.next(), Some(((), RowNumber::from(0))));
    assert_eq!(rows.len(), count - 3);
    assert_eq!(
        row_lookup::numbered_rows(std::iter::empty::<()>()).next(),
        None
    );
}

#[test]
fn an_index_answers_each_keys_rows_in_row_order() {
    let indexes = crate::IndexBuilder::new(instrumentation::Off);
    for base in [0, 1_u64 << 40_u32] {
        let keys = [base + 1, base, base + 1, base + 2, base + 1].map(IndexKey::from);
        let mut spare = IndexSpare::default();
        let mut seen = 0;
        let built = indexes.build(keys.iter().copied().inspect(|_| seen += 1), &mut spare);
        assert_eq!(seen, keys.len(), "visits each input once");
        let provided = indexes.build(keys.into_iter(), &mut spare);
        for index in [&built, &provided] {
            assert_eq!(
                row_lookup::get(index, (base + 1).into()).0,
                [0, 2, 4].map(RowNumber::from),
                "postings retain order"
            );
            assert_eq!(
                row_lookup::get(index, base.into()).0,
                [RowNumber::from(1)],
                "second key"
            );
            assert!(
                row_lookup::get(index, u64::MAX.into()).0.is_empty(),
                "missing key"
            );
        }
    }
    // Golden outputs from build 139's rotate/XOR/wrapping-multiply loop.
    for (cells, expected) in [
        (
            &[u64::MAX, 0x1234_5678_9abc_def0][..],
            0xce08_02f3_c99a_6e69,
        ),
        (
            &[0x8000_0000_0000_0001, 0xfeed_face_dead_beef, u64::MAX],
            0x7ca3_27e0_351a_52e2,
        ),
    ] {
        let combined = row_lookup::key_of(cells.iter().copied().map(CellWord::from));
        assert_eq!(
            u64::from(combined),
            expected,
            "historical ordered key for {cells:?}"
        );
    }
    let word = u64::MAX;
    assert_eq!(
        u64::from(row_lookup::key_of([CellWord::from(word)].into_iter())),
        word,
        "one-cell key is unchanged"
    );
    assert_eq!(
        u64::from(row_lookup::key_of([].into_iter())),
        0,
        "empty key"
    );
    let mut spare = IndexSpare::default();
    let keys: Vec<_> = (0_u32..1024)
        .map(|row| IndexKey::from(u64::MAX - u64::from((row * 7) % 29)))
        .collect();
    let built = indexes.build(keys.iter().copied(), &mut spare);
    for bucket in 0..29_u64 {
        let key = IndexKey::from(u64::MAX - bucket);
        let expected: Vec<_> = (0_u32..)
            .zip(&keys)
            .filter_map(|(ordinal, &seen)| (seen == key).then_some(RowNumber::from(ordinal)))
            .collect();
        assert_eq!(row_lookup::get(&built, key).0, expected);
    }
}

#[test]
fn a_given_back_index_lends_its_buffers_to_the_next() {
    let indexes = crate::IndexBuilder::new(instrumentation::Off);
    for base in [0, 1_u64 << 40_u32] {
        let mut spare = IndexSpare::default();
        let mut keys = Vec::with_capacity(128);
        keys.extend((0_u64..64).map(|ordinal| IndexKey::from(base + ordinal % 63)));
        let address = keys.as_ptr();
        let index = indexes.build(keys.into_iter(), &mut spare);
        let postings = row_lookup::get(&index, base.into()).0.as_ptr();
        row_lookup::give_back(index, &mut spare);
        // For dense keys 0..=62, the 64 offsets and 64 rows fit either buffer.
        let dense_buffers = (base == 0).then(|| {
            let row_buffer = take_buffer(&mut spare);
            let offset_buffer = take_buffer(&mut spare);
            assert_eq!(row_buffer.as_ptr(), postings, "retained dense rows");
            assert!(offset_buffer.capacity() >= 64, "retained dense offsets");
            let addresses = [row_buffer.as_ptr(), offset_buffer.as_ptr()];
            retain_buffer(&mut spare, offset_buffer);
            retain_buffer(&mut spare, row_buffer);
            addresses
        });
        assert_eq!(
            spare.as_ref().keys.as_ptr(),
            address,
            "fitting owned input was retained"
        );
        let reused = indexes.build(
            (0_u32..64).map(|ordinal| IndexKey::from(base + u64::from(ordinal % 63))),
            &mut spare,
        );
        assert_eq!(
            spare.as_ref().keys.as_ptr(),
            address,
            "generated keys reused the same allocation"
        );
        if let Some(addresses) = dense_buffers {
            assert_eq!(
                take_buffer(&mut spare).capacity(),
                0,
                "warm dense build took both buffers"
            );
            row_lookup::give_back(reused, &mut spare);
            let rows = take_buffer(&mut spare);
            let offsets = take_buffer(&mut spare);
            assert_ne!(rows.as_ptr(), offsets.as_ptr(), "independent dense buffers");
            assert!(
                addresses.contains(&rows.as_ptr()),
                "dense row buffer reused"
            );
            assert!(
                addresses.contains(&offsets.as_ptr()),
                "dense offset buffer reused"
            );
        } else {
            assert_eq!(
                row_lookup::get(&reused, base.into()).0.as_ptr(),
                postings,
                "sparse row buffer reused"
            );
        }
    }
    let mut spare = IndexSpare::default();
    let keys = vec![IndexKey::from(0); 65_537];
    row_lookup::give_back(indexes.build(keys.into_iter(), &mut spare), &mut spare);
    assert_eq!(
        spare.as_ref().keys.capacity(),
        0,
        "oversized scratch is released"
    );
}

#[test]
fn interrupted_key_generation_keeps_the_workers_warm_buffer() {
    let kit = Recorder::default();
    let indexes = crate::IndexBuilder::new(kit.clone());
    let mut spare = IndexSpare::default();
    let input = [IndexKey::from(7); 3];
    row_lookup::give_back(indexes.build(input.into_iter(), &mut spare), &mut spare);
    let original = spare.as_ref().keys.as_ptr();
    let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let keys = input.into_iter().enumerate().map(|(pos, key)| {
            assert_ne!(pos, 1, "interrupt after emitting one key");
            key
        });
        indexes.build(keys, &mut spare)
    }));
    drop(interrupted.expect_err("generator interrupted"));
    assert_eq!(
        kit.0.lock().expect("events").len(),
        2,
        "an interrupted iterator never enters a postings span"
    );
    assert_eq!(spare.as_ref().keys.as_ptr(), original);
    let complete = indexes.build(input.into_iter(), &mut spare);
    assert_eq!(
        row_lookup::get(&complete, 7.into()).0,
        [0, 1, 2].map(RowNumber::from)
    );
}

#[test]
fn retained_buffers_obey_each_source_capacity_bound() {
    let indexes = crate::IndexBuilder::new(instrumentation::Off);
    let mut held = IndexSpare::default();
    retain_buffer(&mut held, Vec::with_capacity(1 << 20_u32));
    retain_buffer(&mut held, Vec::with_capacity(1));
    assert_eq!(
        take_buffer(&mut held).capacity(),
        1 << 20_u32,
        "full buffer retained"
    );
    assert_eq!(
        take_buffer(&mut held).capacity(),
        0,
        "excess buffer discarded"
    );
    retain_buffer(&mut held, Vec::with_capacity((1 << 20_u32) + 1));
    assert_eq!(
        take_buffer(&mut held).capacity(),
        0,
        "individual oversized buffer is discarded"
    );
    let make_map = |capacity| {
        let mut map = rustc_hash::FxHashMap::default();
        map.reserve(capacity);
        map
    };
    retain_map(&mut held, make_map(4097));
    assert_eq!(
        take_map(&mut held, 0.into()).capacity(),
        0,
        "oversized map discarded"
    );
    for _ in 0_u32..65 {
        retain_map(&mut held, make_map(2));
    }
    for _ in 0_u32..64 {
        assert!(
            take_map(&mut held, 0.into()).capacity() > 0,
            "fitting map retained"
        );
    }
    assert_eq!(
        take_map(&mut held, 0.into()).capacity(),
        0,
        "excess map discarded"
    );
    take_order(&mut held).reserve(65_537);
    row_lookup::give_back(
        indexes.build(std::iter::once(u64::MAX.into()), &mut held),
        &mut held,
    );
    assert_eq!(
        take_order(&mut held).capacity(),
        0,
        "oversized sparse row scratch discarded"
    );
    held.as_mut().fill.reserve(65_537);
    row_lookup::give_back(
        indexes.build(std::iter::once(0.into()), &mut held),
        &mut held,
    );
    assert_eq!(
        held.as_ref().fill.capacity(),
        0,
        "oversized dense cursor scratch discarded"
    );
}

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{Arc, Mutex};

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Enter(PointName),
    Leave(PointName, Vec<(&'static str, u64)>),
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Event>>>);

impl Instruments for Recorder {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.0.lock().expect("event list").push(Event::Enter(point));
        point
    }
    fn leave(&self, start: PointName, counts: &[MeasurementCount]) {
        let mut observed: Vec<_> = counts
            .iter()
            .map(|count| (count.name.into(), u64::from(count.value)))
            .collect();
        observed.sort_unstable();
        self.0
            .lock()
            .expect("event list")
            .push(Event::Leave(start, observed));
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {
        panic!("table emitted an unexpected outcome");
    }
}

#[test]
fn table_enters_every_point() {
    let kit = Recorder::default();
    let indexes = crate::IndexBuilder::new(kit.clone());
    let mut spare = IndexSpare::default();
    let keys = [11.into(); 2].into_iter().inspect(|_| {
        assert!(
            kit.0.lock().expect("events").is_empty(),
            "key preparation precedes the span"
        );
    });
    let built = indexes.build(keys, &mut spare);
    assert_eq!(row_lookup::get(&built, 11.into()).0.len(), 2);
    let empty = indexes.build(std::iter::empty(), &mut spare);
    assert_eq!(row_lookup::get(&empty, 11.into()).0, []);
    let point = PointName::from("table.row_lookup.build");
    assert_eq!(
        kit.0.lock().expect("events").as_slice(),
        &[
            Event::Enter(point),
            Event::Leave(point, vec![("rows_in", 2), ("rows_out", 2)]),
            Event::Enter(point),
            Event::Leave(point, vec![("rows_in", 0), ("rows_out", 0)]),
        ]
    );
}

#[test]
fn non_zero_based_and_nullable_dense_keys_use_offset_csr() {
    let indexes = crate::IndexBuilder::new(instrumentation::Off);
    let mut spare = IndexSpare::default();
    let base = 42_u64 << 32_u32;
    // Dense node-ID-like keys with a high file-id prefix and embedded NULLs.
    let mut keys = Vec::new();
    for offset in 0_u64..1000 {
        keys.push(IndexKey::from(base + (offset % 250)));
        if offset % 100 == 0 {
            keys.push(IndexKey::from(u64::MAX));
        }
    }
    let built = indexes.build(keys.iter().copied(), &mut spare);
    assert!(
        !built.as_ref().offsets.is_empty() && built.as_ref().spans.is_empty(),
        "offset-based dense CSR must be selected for clustered high-base keys with NULLs"
    );
    // Verify present keys, NULL key, below-base key, and max+1 (must never alias NULL bucket).
    assert_eq!(row_lookup::get(&built, IndexKey::from(base)).0.len(), 4);
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(base + 249)).0.len(),
        4
    );
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(u64::MAX)).0.len(),
        10
    );
    assert_eq!(row_lookup::get(&built, IndexKey::from(base - 1)).0, []);
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(base + 250)).0,
        [],
        "max_present + 1 must not alias the trailing NULL bucket"
    );
}

#[test]
fn dense_layout_handles_large_sequential_keys_above_zero_dense_max_span() {
    let indexes = crate::IndexBuilder::new(instrumentation::Off);
    let mut spare = IndexSpare::default();
    let count = 270_000_u64;
    let keys: Vec<_> = (0..count).map(IndexKey::from).collect();
    let built = indexes.build(keys.into_iter(), &mut spare);
    assert!(
        !built.as_ref().offsets.is_empty() && built.as_ref().spans.is_empty(),
        "dense sequential keys above ZERO_DENSE_MAX_SPAN must select dense CSR when span < key_count"
    );
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(0)).0,
        [RowNumber::from(0)]
    );
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(135_000)).0,
        [RowNumber::from(135_000)]
    );
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(count - 1)).0,
        [RowNumber::from(269_999)]
    );
    assert_eq!(row_lookup::get(&built, IndexKey::from(count)).0, []);

    // Wide low-density keys must still select the sparse hash layout.
    let sparse_keys = [0_u64, 1_000_000_u64].map(IndexKey::from);
    let sparse_built = indexes.build(sparse_keys.into_iter(), &mut spare);
    assert!(
        sparse_built.as_ref().offsets.is_empty() && !sparse_built.as_ref().spans.is_empty(),
        "wide low-density keys must remain on the sparse layout"
    );
    assert_eq!(
        row_lookup::get(&sparse_built, IndexKey::from(1_000_000)).0,
        [RowNumber::from(1)]
    );
}

#[test]
fn sparse_index_handles_empty_duplicates_high_cardinality_and_collision_edges() {
    let indexes = crate::IndexBuilder::new(instrumentation::Off);
    let mut spare = IndexSpare::default();

    // 1. Empty input builds an empty index without disturbing spare buffers.
    let empty = indexes.build(std::iter::empty(), &mut spare);
    assert_eq!(row_lookup::get(&empty, IndexKey::from(0)).0, []);
    assert_eq!(row_lookup::get(&empty, IndexKey::from(u64::MAX)).0, []);
    row_lookup::give_back(empty, &mut spare);

    // 2. Seed a small pooled map, then run a high-cardinality (> MAP_CAPACITY = 4096) sparse build.
    //    Verify exact order preservation for unique + duplicated keys AND that the pooled small
    //    map is preserved instead of being evicted and discarded by the oversized build.
    let small_sparse = [0_u64, 1_u64 << 40_u32, 0_u64].map(IndexKey::from);
    row_lookup::give_back(
        indexes.build(small_sparse.into_iter(), &mut spare),
        &mut spare,
    );
    assert_eq!(spare.as_ref().maps.len(), 1_usize, "small map pooled");

    let count = 5_000_usize;
    let mut keys = Vec::with_capacity(count);
    for idx in 0..count {
        let raw = if idx % 5 == 0 {
            // Heavy duplicate key near u64::MAX
            u64::MAX - 1
        } else if idx % 7 == 0 {
            // Exact NULL sentinel
            u64::MAX
        } else {
            // High-bit-only differing keys (node-id-like `(file << 32) | 7`)
            (u64::try_from(idx).expect("idx fits u64") << 32_u32) | 7_u64
        };
        keys.push(IndexKey::from(raw));
    }
    let built = indexes.build(keys.iter().copied(), &mut spare);
    assert!(
        built.as_ref().offsets.is_empty() && !built.as_ref().spans.is_empty(),
        "high-bit wide keys must use the sparse layout"
    );
    assert_eq!(
        spare.as_ref().maps.len(),
        1_usize,
        "oversized sparse build must not evict pooled small map"
    );

    // Verify duplicated keys preserve exact ascending row order.
    let expected_dup: Vec<RowNumber> = (0..count)
        .filter(|idx| idx % 5 == 0)
        .map(|idx| RowNumber::from(u32::try_from(idx).expect("row fits u32")))
        .collect();
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(u64::MAX - 1)).0,
        expected_dup.as_slice()
    );

    let expected_null: Vec<RowNumber> = (0..count)
        .filter(|idx| idx % 5 != 0 && idx % 7 == 0)
        .map(|idx| RowNumber::from(u32::try_from(idx).expect("row fits u32")))
        .collect();
    assert_eq!(
        row_lookup::get(&built, IndexKey::from(u64::MAX)).0,
        expected_null.as_slice()
    );

    // Verify unique high-bit keys (length == 1 fast path) and absent probes.
    for idx in [1_usize, 2, 3, 4, 6, 4_999] {
        if idx % 5 != 0 && idx % 7 != 0 {
            let key = IndexKey::from((u64::try_from(idx).expect("idx fits u64") << 32_u32) | 7_u64);
            assert_eq!(
                row_lookup::get(&built, key).0,
                &[RowNumber::from(u32::try_from(idx).expect("row fits u32"))]
            );
        }
    }
    assert_eq!(
        row_lookup::get(&built, IndexKey::from((999_999_u64 << 32_u32) | 7_u64)).0,
        []
    );
    assert_eq!(row_lookup::get(&built, IndexKey::from(0_u64)).0, []);
    row_lookup::give_back(built, &mut spare);
}

#[test]
fn large_sparse_index_handles_high_and_low_cardinality_and_frees_oversized_order() {
    let indexes = crate::IndexBuilder::new(instrumentation::Off);
    let mut spare = IndexSpare::default();

    // High-cardinality oversized (> 65_536) sparse keys: exact lookups + oversized `order` released.
    let total = 70_000_usize;
    let high_keys: Vec<IndexKey> = (0..total)
        .map(|idx| IndexKey::from((u64::try_from(idx).expect("fits u64") << 32_u32) | 3_u64))
        .collect();
    let high_index = indexes.build(high_keys.into_iter(), &mut spare);
    assert_eq!(
        spare.as_ref().order.capacity(),
        0,
        "oversized sparse order scratch must be freed promptly"
    );
    assert_eq!(
        row_lookup::get(&high_index, IndexKey::from(3_u64)).0,
        &[RowNumber::from(0)]
    );
    assert_eq!(
        row_lookup::get(&high_index, IndexKey::from((69_999_u64 << 32_u32) | 3_u64)).0,
        &[RowNumber::from(69_999)]
    );
    row_lookup::give_back(high_index, &mut spare);

    // Low-cardinality oversized sparse keys (wide spread prevents dense CSR): small map reservation.
    let low_keys: Vec<IndexKey> = (0..total)
        .map(|idx| IndexKey::from((u64::try_from(idx % 4).expect("fits u64")) << 40_u32))
        .collect();
    let low_index = indexes.build(low_keys.into_iter(), &mut spare);
    assert_eq!(
        row_lookup::get(&low_index, IndexKey::from(2_u64 << 40_u32))
            .0
            .len(),
        total / 4
    );
    assert!(
        low_index.as_ref().spans.capacity() <= 512,
        "low-cardinality oversized sparse index must not over-reserve millions of buckets"
    );
    row_lookup::give_back(low_index, &mut spare);
}

#[test]
fn dense_and_sparse_postings_keep_distinct_high_and_null_keys_across_reuse() {
    let kit = instrumentation::recording::Recorder::default();
    let indexes = crate::IndexBuilder::new(kit.clone());
    let mut spare = IndexSpare::default();
    for base in [u64::MAX - 4, 0, 1_u64 << 40_u32] {
        let next = if base == 0 { u64::MAX - 1 } else { base + 1 };
        let keys = [next, base, u64::MAX, base, next, next, u64::MAX].map(IndexKey::from);
        let index = indexes.build(keys.into_iter(), &mut spare);
        let storage = index.as_ref();
        assert_eq!(
            storage.offsets.is_empty(),
            base == 0,
            "dense and sparse branches must both be exercised"
        );
        assert_eq!(storage.spans.len(), if base == 0 { 3 } else { 0 });
        assert_eq!(
            row_lookup::get(&index, base.into()).0,
            [1_u32, 3].map(RowNumber::from)
        );
        assert_eq!(
            row_lookup::get(&index, next.into()).0,
            [0_u32, 4, 5].map(RowNumber::from)
        );
        assert_eq!(
            row_lookup::get(&index, u64::MAX.into()).0,
            [2_u32, 6].map(RowNumber::from)
        );
        row_lookup::give_back(index, &mut spare);
    }
    let snapshot = kit.snapshot().expect("closed spans");
    let point = &snapshot.threads[&std::thread::current().id()].points["table.row_lookup.build"];
    assert_eq!(point.counts["rows_in"], 21);
    assert_eq!(point.counts["rows_out"], 21);
}

#[cfg(target_pointer_width = "64")]
#[test]
fn oversized_postings_fail_before_borrowing_scratch_or_starting_measurement() {
    let kit = Recorder::default();
    let indexes = crate::IndexBuilder::new(kit.clone());
    let mut spare = IndexSpare::default();
    spare.as_mut().keys.push(IndexKey::from(91));
    let count = usize::try_from(u32::MAX).expect("native width") + 1;
    let oversized = std::iter::repeat_n(IndexKey::from(7), count);
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(indexes.build(oversized, &mut spare));
    }))
    .expect_err("cannot address more than u32::MAX rows");
    assert!(
        failure
            .downcast_ref::<String>()
            .is_some_and(|message| message.contains("posting offsets exceed the row number range"))
    );
    assert_eq!(spare.as_ref().keys, [IndexKey::from(91)]);
    assert_eq!(kit.0.lock().expect("events").len(), 0);
}
