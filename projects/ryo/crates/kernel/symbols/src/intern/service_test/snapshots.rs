//! Snapshot round-trip, corruption rejection, and measurement tests for `intern`.

use super::{symbols, vocabulary};
use crate::intern::interface::InternServicePort as _;
use crate::intern::types::{
    DictionaryBytes, DictionaryRestoreFault, DictionarySnapshot, SlotEndOffset,
};
use crate::lookup::interface::LookupServicePort as _;
use crate::lookup::types::{FrozenDictionary, TextBytes, TextLookup};
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn snapshot_and_restore_round_trips_empty_compact_wide_and_reserved() {
    let symbols = symbols(Off);
    let empty = FrozenDictionary::empty();
    let empty_restored = symbols
        .restore_frozen(symbols.snapshot_frozen(&empty))
        .expect("restore empty");
    assert_eq!(symbols.count(&empty_restored), 0.into());

    // Compact with slot 0 reserved and duplicate spelling in ordinary slot.
    let mut compact_dict = symbols.layer(&FrozenDictionary::empty());
    let reserved_empty = symbols.reserve(&mut compact_dict, b"".as_slice().into());
    let ordinary_empty = symbols.intern(&mut compact_dict, b"".as_slice().into());
    let reserved_only = symbols.reserve(&mut compact_dict, b"ghost".as_slice().into());
    let alpha = symbols.intern(&mut compact_dict, b"alpha".as_slice().into());
    let compact_frozen = symbols.freeze(compact_dict);
    let compact_restored = symbols
        .restore_frozen(symbols.snapshot_frozen(&compact_frozen))
        .expect("restore compact");
    assert_eq!(
        symbols.count(&compact_restored),
        symbols.count(&compact_frozen)
    );
    assert_eq!(
        symbols.text(&compact_restored, reserved_empty),
        b"".as_slice().into()
    );
    assert_eq!(
        symbols.find(&compact_restored, b"".as_slice().into()),
        TextLookup::Found(ordinary_empty)
    );
    assert_eq!(
        symbols.text(&compact_restored, reserved_only),
        b"ghost".as_slice().into()
    );
    assert_eq!(
        symbols.find(&compact_restored, b"ghost".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        symbols.find(&compact_restored, b"alpha".as_slice().into()),
        TextLookup::Found(alpha)
    );

    // Wide + Paired + Persistent multi-layer snapshot round-trip.
    let mut wide_dict = symbols.layer(&compact_restored);
    for idx in 0_u32..400_u32 {
        let word = format!("wide_word_{idx:04}");
        let _id = symbols.intern(&mut wide_dict, word.as_bytes().into());
    }
    let long_word = vec![b'x'; 300_usize];
    let long_id = symbols.intern(&mut wide_dict, long_word.as_slice().into());
    let mid = symbols.freeze(wide_dict);
    let mut layer2 = symbols.layer(&mid);
    let extra = symbols.intern(&mut layer2, b"layered_extra".as_slice().into());
    let final_frozen = symbols.freeze(layer2);
    let restored = symbols
        .restore_frozen(symbols.snapshot_frozen(&final_frozen))
        .expect("restore wide");
    assert_eq!(symbols.count(&restored), symbols.count(&final_frozen));
    assert_eq!(
        symbols.find(&restored, long_word.as_slice().into()),
        TextLookup::Found(long_id)
    );
    assert_eq!(
        symbols.find(&restored, b"layered_extra".as_slice().into()),
        TextLookup::Found(extra)
    );
    for raw in 0_u32..u32::try_from(u64::from(symbols.count(&final_frozen))).expect("slot count") {
        let id = raw.into();
        let spelling = symbols.text(&final_frozen, id);
        assert_eq!(symbols.text(&restored, id), spelling);
        assert_eq!(
            symbols.find(&restored, spelling),
            symbols.find(&final_frozen, spelling)
        );
    }
}

#[test]
fn restore_frozen_rejects_corrupted_snapshots() {
    let symbols = symbols(Off);
    let make_ends = |raw: &[u32]| raw.iter().copied().map(SlotEndOffset).collect();
    assert_eq!(
        symbols
            .restore_frozen(DictionarySnapshot {
                bytes: DictionaryBytes(b"abc".to_vec()),
                ends: vec![],
                reserved: vec![],
            })
            .unwrap_err(),
        DictionaryRestoreFault::InvalidBoundaries
    );
    assert_eq!(
        symbols
            .restore_frozen(DictionarySnapshot {
                bytes: DictionaryBytes(b"abcd".to_vec()),
                ends: make_ends(&[3, 2]),
                reserved: vec![],
            })
            .unwrap_err(),
        DictionaryRestoreFault::InvalidBoundaries
    );
    assert_eq!(
        symbols
            .restore_frozen(DictionarySnapshot {
                bytes: DictionaryBytes(b"abcd".to_vec()),
                ends: make_ends(&[2, 3]),
                reserved: vec![],
            })
            .unwrap_err(),
        DictionaryRestoreFault::InvalidBoundaries
    );
    assert_eq!(
        symbols
            .restore_frozen(DictionarySnapshot {
                bytes: DictionaryBytes(b"abcd".to_vec()),
                ends: make_ends(&[2, 4]),
                reserved: vec![2.into()],
            })
            .unwrap_err(),
        DictionaryRestoreFault::InvalidReservedSlot
    );
    assert_eq!(
        symbols
            .restore_frozen(DictionarySnapshot {
                bytes: DictionaryBytes(b"abcd".to_vec()),
                ends: make_ends(&[2, 4]),
                reserved: vec![1.into(), 0.into()],
            })
            .unwrap_err(),
        DictionaryRestoreFault::InvalidReservedSlot
    );
    assert_eq!(
        symbols
            .restore_frozen(DictionarySnapshot {
                bytes: DictionaryBytes(b"abab".to_vec()),
                ends: make_ends(&[2, 4]),
                reserved: vec![],
            })
            .unwrap_err(),
        DictionaryRestoreFault::DuplicateOrdinarySpelling
    );
}

#[test]
fn worker_layer_measures_new_and_existing_spellings_without_changing_slot_identity() {
    let recorder = Recorder::default();
    let symbols = symbols(recorder.clone());
    let mut words = symbols.layer(&FrozenDictionary::empty());
    let name = TextBytes::from(&b"one"[..]);
    assert_eq!(symbols.find(&words, name), TextLookup::Missing);
    assert_eq!(symbols.intern(&mut words, name), 0.into());
    assert_eq!(symbols.intern(&mut words, name), 0.into());
    assert_eq!(symbols.find(&words, name), TextLookup::Found(0.into()));
    assert_eq!(symbols.text(&words, 0.into()), name);
    let snapshot = recorder.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["symbols.intern"].calls, 2);
    assert_eq!(points["symbols.find"].calls, 2);
}

#[test]
fn seeded_worker_uses_the_same_recorder_and_owns_its_suffix() {
    let recorder = Recorder::default();
    let symbols = symbols(recorder.clone());
    let dictionaries = symbols.clone();
    let mut words = dictionaries.layer(&FrozenDictionary::empty());
    let known = TextBytes::from(&b"known"[..]);
    let appended = TextBytes::from(&b"appended"[..]);
    let id = symbols.intern(&mut words, known);
    let seed = symbols.freeze(words);
    let worker_id = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut worker = dictionaries.seeded(&seed);
                assert_eq!(symbols.find(&worker, known), TextLookup::Found(id));
                assert_ne!(symbols.intern(&mut worker, appended), id);
                symbols.clear(&mut worker);
                assert_eq!(symbols.find(&worker, known), TextLookup::Missing);
                std::thread::current().id()
            })
            .join()
            .expect("worker")
    });
    assert_eq!(symbols.find(&seed, appended), TextLookup::Missing);
    let snapshot = recorder.snapshot().expect("closed spans");
    let worker = &snapshot.threads[&worker_id].points;
    assert_eq!(worker["symbols.intern"].calls, 1);
    assert_eq!(worker["symbols.find"].calls, 2);
    let owner = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(owner["symbols.intern"].calls, 1);
    assert_eq!(owner["symbols.find"].calls, 1);
}

#[test]
fn snapshot_membership_checks_do_not_duplicate_explicit_lookup_measurements() {
    let recorder = Recorder::default();
    let symbols = symbols(recorder.clone());
    let mut layer = symbols.layer(&FrozenDictionary::empty());
    let word = TextBytes::from(b"ordinary".as_slice());
    let ordinary = symbols.intern(&mut layer, word);
    let reserved = symbols.reserve(&mut layer, word);
    let frozen = symbols.freeze(layer);
    assert_eq!(symbols.find(&frozen, word), TextLookup::Found(ordinary));
    let snapshot = symbols.snapshot_frozen(&frozen);
    assert_eq!(snapshot.reserved, vec![reserved]);
    let recording = recorder.snapshot().expect("closed spans");
    let points = &recording.threads[&std::thread::current().id()].points;
    assert_eq!(points["symbols.find"].calls, 1);
}

#[test]
fn clear_releases_oversized_suffix_and_preserves_subsequent_interning() {
    let symbols = symbols(Off);
    let base_dict = vocabulary();
    let base_count = symbols.count(&base_dict);
    let mut words = symbols.layer(&base_dict);
    for idx in 0_u32..10_000_u32 {
        let spelling = format!("giant_symbol_{idx:05}_padding");
        let _id = symbols.intern(&mut words, spelling.as_bytes().into());
    }
    assert!(matches!(
        words.own,
        crate::intern::types::OwnedSuffix::Allocated(_)
    ));
    symbols.clear(&mut words);
    assert!(
        matches!(words.own, crate::intern::types::OwnedSuffix::Empty),
        "oversized suffix must be released on clear instead of staying ratcheted"
    );
    assert_eq!(symbols.count(&words), base_count);
    let fresh = TextBytes::from(b"next_file_word".as_slice());
    let id = symbols.intern(&mut words, fresh);
    assert_eq!(symbols.find(&words, fresh), TextLookup::Found(id));
    assert_eq!(symbols.text(&words, id), fresh);
    assert_eq!(
        symbols.find(&words, b"print".as_slice().into()),
        TextLookup::Found(3.into())
    );
}
