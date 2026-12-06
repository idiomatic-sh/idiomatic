use super::service::{retain_buffer, retain_map, take_buffer, take_map, take_order};
use crate::row_lookup::service as row_lookup;
use crate::{CellWord, IndexKey, IndexSpare, RowNumber};

#[test]
fn an_index_answers_each_keys_rows_in_row_order() {
    for base in [0, 1_u64 << 40_u32] {
        let keys = [base + 1, base, base + 1, base + 2, base + 1].map(IndexKey::from);
        let mut spare = IndexSpare::default();
        let mut seen = std::cell::Cell::new(0_usize);
        let built = row_lookup::build(
            keys.len().into(),
            |row| {
                seen.set(seen.get() + 1);
                *keys
                    .get(usize::try_from(u32::from(row)).expect("fixture ordinal"))
                    .expect("valid row")
            },
            &mut spare,
            &ryo_measure::instruments::service::off(),
        );
        assert_eq!(*seen.get_mut(), keys.len(), "visits each input once");
        let provided = row_lookup::from_keys(
            keys.len().into(),
            keys.to_vec(),
            &mut spare,
            &ryo_measure::instruments::service::off(),
        );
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
}

#[test]
fn a_given_back_index_lends_its_buffers_to_the_next() {
    for base in [0, 1_u64 << 40_u32] {
        let mut spare = IndexSpare::default();
        let mut keys = Vec::with_capacity(128);
        keys.extend((0_u64..64).map(|ordinal| IndexKey::from(base + ordinal % 63)));
        let address = keys.as_ptr();
        let index = row_lookup::from_keys(
            keys.len().into(),
            keys,
            &mut spare,
            &ryo_measure::instruments::service::off(),
        );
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
        let mut next = row_lookup::take_keys(&mut spare);
        assert_eq!(next.as_ptr(), address, "fitting keys reused");
        next.clear();
        next.extend((0_u64..64).map(|ordinal| IndexKey::from(base + ordinal % 63)));
        let reused = row_lookup::from_keys(
            next.len().into(),
            next,
            &mut spare,
            &ryo_measure::instruments::service::off(),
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
    row_lookup::give_back(
        row_lookup::from_keys(
            keys.len().into(),
            keys,
            &mut spare,
            &ryo_measure::instruments::service::off(),
        ),
        &mut spare,
    );
    assert_eq!(
        row_lookup::take_keys(&mut spare).capacity(),
        0,
        "oversized scratch is released"
    );
}

#[test]
fn retained_buffers_obey_each_source_capacity_bound() {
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
        row_lookup::build(
            1.into(),
            |_| u64::MAX.into(),
            &mut held,
            &ryo_measure::instruments::service::off(),
        ),
        &mut held,
    );
    assert_eq!(
        take_order(&mut held).capacity(),
        0,
        "oversized sorted scratch discarded"
    );
}

use ryo_measure::{Instruments, OutcomeName, PointName, RowsIn, RowsOut};
use std::sync::{Arc, Mutex};

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Enter(PointName),
    Leave(PointName, RowsIn, RowsOut),
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Event>>>);

impl Instruments for Recorder {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.0.lock().expect("event list").push(Event::Enter(point));
        point
    }
    fn leave(&self, start: PointName, rows_in: RowsIn, rows_out: RowsOut) {
        self.0
            .lock()
            .expect("event list")
            .push(Event::Leave(start, rows_in, rows_out));
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {
        panic!("table emitted an unexpected outcome");
    }
}

#[test]
fn table_enters_every_point() {
    let kit = Recorder::default();
    let mut spare = IndexSpare::default();
    let built = row_lookup::build(2.into(), |_| 11.into(), &mut spare, &kit);
    assert_eq!(row_lookup::get(&built, 11.into()).0.len(), 2);
    let empty = row_lookup::from_keys(0.into(), Vec::new(), &mut spare, &kit);
    assert_eq!(row_lookup::get(&empty, 11.into()).0, []);
    let point = PointName::from("table.row_lookup.build");
    assert_eq!(
        kit.0.lock().expect("events").as_slice(),
        &[
            Event::Enter(point),
            Event::Leave(point, 2.into(), 2.into()),
            Event::Enter(point),
            Event::Leave(point, 0.into(), 0.into()),
        ]
    );
}
