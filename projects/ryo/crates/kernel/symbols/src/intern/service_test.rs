//! Numbering and layer lifetime tests.
mod reads;

use super::types::{DictionaryRestoreFault, DictionarySnapshot};
use crate::intern::interface::InternServicePort;
use crate::intern::types::Dictionary;
use crate::lookup::interface::LookupServicePort;

use crate::lookup::types::{BodyMatch, FrozenDictionary, TextBytes, TextLookup};

/// Spellings shared by two independent file layers.
fn vocabulary() -> FrozenDictionary {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    for text in [
        b"".as_slice(),
        b"next-token",
        b"matching-delimiter",
        b"print",
        b"eval",
        b"print",
    ] {
        let _id = symbols.intern(&mut words, text.into());
    }
    symbols.freeze(words)
}

#[test]
fn a_base_text_keeps_its_base_code() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&vocabulary());
    assert_eq!(
        symbols.intern(&mut file, b"eval".as_slice().into()),
        4.into()
    );
    assert_eq!(symbols.intern(&mut file, b"".as_slice().into()), 0.into());
}

#[test]
fn a_file_text_is_coded_after_the_base_words_once() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&vocabulary());
    let text = b"new".as_slice().into();
    assert_eq!(symbols.intern(&mut file, text), 5.into());
    assert_eq!(symbols.intern(&mut file, text), 5.into());
}

#[test]
fn the_last_file_words_are_forgotten() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&vocabulary());
    let spelling = b"first".as_slice().into();
    let _id = symbols.intern(&mut file, spelling);
    symbols.clear(&mut file);
    assert_eq!(symbols.find(&file, spelling), TextLookup::Missing);
    assert_eq!(symbols.count(&file), 5.into());
}

#[test]
fn word_zero_is_the_empty_text() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&vocabulary());
    let empty = b"".as_slice().into();
    assert_eq!(symbols.text(&file, 0.into()), empty);
    assert_eq!(symbols.intern(&mut file, empty), 0.into());
}

#[test]
fn the_base_texts_follow_the_fixed_names() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&vocabulary());
    assert_eq!(
        symbols.intern(&mut file, b"print".as_slice().into()),
        3.into()
    );
    assert_eq!(
        symbols.intern(&mut file, b"eval".as_slice().into()),
        4.into()
    );
}

#[test]
fn reserved_empty_text_differs_from_interned_empty_text() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&FrozenDictionary::default());
    let empty = TextBytes::from(b"".as_slice());
    let first = symbols.reserve(&mut file, empty);
    let id = symbols.intern(&mut file, empty);
    assert_ne!(id, first);
    assert_eq!(symbols.text(&file, first), symbols.text(&file, id));
    assert_eq!(symbols.find(&file, empty), TextLookup::Found(id));
}

#[test]
fn numbers_below_the_frozen_count_are_the_same_in_every_layer() {
    let symbols = crate::factory::new(instrumentation::Off);
    let frozen = vocabulary();
    for mut file in [symbols.layer(&frozen), symbols.layer(&frozen)] {
        assert_eq!(
            BodyMatch::from((symbols.base(&file), &frozen)),
            BodyMatch::Shared
        );
        assert_eq!(
            symbols.intern(&mut file, b"print".as_slice().into()),
            3.into()
        );
    }
}

/// Verify visibility for equal ordinary and reserved slots after a snapshot.
fn snapshot_contract(snapshot: impl FnOnce(Dictionary) -> Dictionary) {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut root = symbols.layer(&vocabulary());
    let reserved_text = b"reserved".as_slice().into();
    let reserved = symbols.reserve(&mut root, reserved_text);
    let mut file = symbols.layer(&symbols.freeze(root));
    let additional = symbols.reserve(&mut file, reserved_text);
    let new_text = b"ordinary".as_slice().into();
    let new = symbols.intern(&mut file, new_text);
    let mut restored = snapshot(file);
    assert_eq!(symbols.find(&restored, reserved_text), TextLookup::Missing);
    assert_eq!(symbols.text(&restored, reserved), reserved_text);
    assert_eq!(symbols.text(&restored, additional), reserved_text);
    assert_eq!(symbols.find(&restored, new_text), TextLookup::Found(new));
    let ordinary = symbols.intern(&mut restored, reserved_text);
    assert_ne!(ordinary, reserved);
    assert_ne!(ordinary, additional);
}

#[test]
fn a_reserved_word_stays_reserved_across_freeze_and_layer() {
    let symbols = crate::factory::new(instrumentation::Off);
    snapshot_contract(|words| symbols.layer(&symbols.freeze(words)));
}

#[test]
fn a_reserved_word_stays_reserved_across_share_and_seeded() {
    let symbols = crate::factory::new(instrumentation::Off);
    snapshot_contract(|words| {
        let copy = symbols.seeded(&symbols.share(&words));
        assert_eq!(u64::from(symbols.count(symbols.base(&copy))), 0);
        assert_eq!(symbols.count(&copy), symbols.count(&words));
        copy
    });
}

#[test]
fn two_layers_give_one_id_to_different_own_texts() {
    let symbols = crate::factory::new(instrumentation::Off);
    let frozen = vocabulary();
    let mut first = symbols.layer(&frozen);
    let mut second = symbols.layer(&frozen);
    let id = symbols.intern(&mut first, b"a".as_slice().into());
    assert_eq!(symbols.intern(&mut second, b"b".as_slice().into()), id);
    assert_ne!(symbols.text(&first, id), symbols.text(&second, id));
}

#[test]
fn clear_gives_a_voided_id_to_another_text() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&vocabulary());
    let first = symbols.intern(&mut file, b"old".as_slice().into());
    symbols.clear(&mut file);
    let id = symbols.intern(&mut file, b"new".as_slice().into());
    assert_eq!(id, first);
    assert_eq!(symbols.text(&file, id), b"new".as_slice().into());
}

/// A full dictionary can still serve existing names, but neither kind of insertion may mutate it.
#[test]
fn exhaustion_rejects_new_slots_before_mutation() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&vocabulary());
    let existing = symbols.intern(&mut words, b"print".as_slice().into());
    let missing = TextBytes::from(b"overflow".as_slice());
    for end in [u64::from(u32::MAX) + 1, u64::MAX] {
        words.next = end.into();
        assert_eq!(
            symbols.intern(&mut words, b"print".as_slice().into()),
            existing
        );
        let _intern = catch_unwind(AssertUnwindSafe(|| symbols.intern(&mut words, missing)))
            .expect_err("intern must reject an exhausted dictionary");
        let _reserve = catch_unwind(AssertUnwindSafe(|| symbols.reserve(&mut words, missing)))
            .expect_err("reserve must reject an exhausted dictionary");
        assert_eq!(symbols.count(&words), end.into());
        assert!(words.own.is_none(), "overflow allocated a writable suffix");
        assert_eq!(symbols.find(&words, missing), TextLookup::Missing);
    }
}

#[test]
fn stream_keeps_prefix_on_error() {
    use core::cell::RefCell;
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let events = RefCell::new(Vec::new());
    let stream = [
        Ok(b"a".as_slice()),
        Ok(b"a".as_slice()),
        Err(3_u8),
        Ok(b"tail".as_slice()),
    ];
    let input = stream
        .into_iter()
        .inspect(|_| events.borrow_mut().push("poll"));
    let mut ids = Vec::new();
    let result = symbols.intern_all(&mut words, input, &mut ids);
    assert_eq!(result, Err(3));
    assert_eq!(ids, [0.into(), 0.into()]);
    assert_eq!(*events.borrow(), ["poll", "poll", "poll"]);
    let mut empty = Vec::new();
    symbols
        .intern_all(&mut words, Vec::<Result<Vec<u8>, u8>>::new(), &mut empty)
        .unwrap();
    assert_eq!(empty, []);
}

/// Retained versions share membership roots and expose only their own visible IDs.
#[test]
fn retained_snapshots_share_pages_and_limit_visible_ids() {
    use crate::lookup::types::{SymbolSnapshot, TextId};
    use std::sync::Arc;
    let symbols = crate::factory::new(instrumentation::Off);

    let mut worker = symbols.layer(&FrozenDictionary::default());
    let mut snapshots: Vec<FrozenDictionary> = Vec::new();
    let mut sealed_transitions = 0_usize;
    for id in 0_u32..1024 {
        let bytes = id.to_le_bytes();
        let text = TextBytes::from(bytes.as_slice());
        let actual = if id.is_multiple_of(7) {
            symbols.reserve(&mut worker, text)
        } else {
            symbols.intern(&mut worker, text)
        };
        assert_eq!(actual, TextId::from(id));
        assert_eq!(
            crate::lookup::types::BoundaryCount::from(
                &worker
                    .own
                    .as_ref()
                    .expect("a write created the suffix")
                    .boundaries
            )
            .0
            .saturating_sub(1),
            1,
            "a new write cannot copy the shared prefix"
        );
        let frozen = symbols.share(&worker);
        assert_eq!(
            BodyMatch::from((&symbols.share(&worker), &frozen)),
            BodyMatch::Shared
        );
        if let SymbolSnapshot::Persistent { history, .. } = frozen.0.as_ref() {
            assert!(history.pending.as_ref().is_none_or(|part| part.count.0 < 8));
            if let Some(earlier) = snapshots.last()
                && let SymbolSnapshot::Persistent { history: older, .. } = earlier.0.as_ref()
                && let (Some(new), Some(old)) = (&history.members.node, &older.members.node)
                && Arc::ptr_eq(old, new)
            {
                sealed_transitions += 1;
            }
        }
        snapshots.push(frozen);
    }
    assert!(
        sealed_transitions > 20,
        "unchanged root addresses across many unique additions prove bounded writes retain the index"
    );
    for (offset, snapshot) in snapshots.iter().enumerate() {
        let n = u32::try_from(offset).unwrap();
        for id in [0, n / 2, n] {
            let bytes = id.to_le_bytes();
            let expected = TextBytes::from(bytes.as_slice());
            assert_eq!(symbols.text(snapshot, TextId::from(id)), expected);
            let lookup = if id.is_multiple_of(7) {
                TextLookup::Missing
            } else {
                TextLookup::Found(TextId::from(id))
            };
            assert_eq!(symbols.find(snapshot, expected), lookup);
        }
        assert_eq!(
            symbols.find(snapshot, (n + 1).to_le_bytes().as_slice().into()),
            TextLookup::Missing
        );
    }
}

/// All children retain the same common index across several private writes and a reset.
#[test]
fn workers_share_one_index_at_the_common_seed_boundary() {
    use crate::lookup::types::SymbolSnapshot;
    let symbols = crate::factory::new(instrumentation::Off);

    let mut owner = symbols.layer(&FrozenDictionary::default());
    for id in 0_u32..1023 {
        let _id = symbols.intern(&mut owner, id.to_le_bytes().as_slice().into());
        let _view = symbols.share(&owner);
    }
    let seed = symbols.freeze(owner);
    let SymbolSnapshot::Persistent {
        history: seed_history,
        ..
    } = seed.0.as_ref()
    else {
        panic!("fragmented seed");
    };
    let original = <&[u8]>::from(symbols.text(&seed, 1022.into())).as_ptr();
    let mut retained = Vec::new();
    for branch in 0_u32..16 {
        let mut worker = if branch.is_multiple_of(2) {
            symbols.layer(&seed)
        } else {
            symbols.seeded(&seed)
        };
        for edit in 0_u32..8 {
            let text = (1023 + 8 * branch + edit).to_le_bytes();
            let id = symbols.intern(&mut worker, text.as_slice().into());
            let view = symbols.share(&worker);
            assert_eq!(
                symbols.find(&view, text.as_slice().into()),
                TextLookup::Found(id)
            );
            assert_eq!(
                <&[u8]>::from(symbols.text(&view, 1022.into())).as_ptr(),
                original
            );
            let SymbolSnapshot::Persistent { history, .. } = view.0.as_ref() else {
                panic!("fragmented child");
            };
            if edit == 0 {
                let previous = seed_history.family.as_ref().unwrap();
                let current = history.family.as_ref().unwrap();
                assert_eq!(previous == current, branch == 0);
            }
            retained.push(view);
        }
        symbols.clear(&mut worker);
        assert_eq!(
            u64::from(symbols.count(&worker)),
            if branch.is_multiple_of(2) { 1023 } else { 0 }
        );
    }
    for (offset, view) in retained.iter().enumerate() {
        let branch = u32::try_from(offset / 8).unwrap();
        let other = (1023 + ((branch + 1) % 16) * 8).to_le_bytes();
        assert_eq!(
            symbols.find(view, other.as_slice().into()),
            TextLookup::Missing
        );
    }
}

/// Repeatedly forking a single child advances the existing size classes instead of indexing its ancestors.
#[test]
fn successive_single_child_layers_keep_the_parent_indexes() {
    use crate::lookup::types::SymbolSnapshot;
    let symbols = crate::factory::new(instrumentation::Off);

    let mut owner = symbols.layer(&FrozenDictionary::default());
    for id in 0_u32..1024 {
        let _id = symbols.intern(&mut owner, id.to_le_bytes().as_slice().into());
    }
    let mut parent = symbols.freeze(owner);
    let original = <&[u8]>::from(symbols.text(&parent, 0.into())).as_ptr();
    let mut held = Vec::new();
    for id in 1024_u32..2048 {
        let mut worker = if id.is_multiple_of(2) {
            symbols.layer(&parent)
        } else {
            symbols.seeded(&parent)
        };
        let bytes = id.to_le_bytes();
        assert_eq!(
            symbols.intern(&mut worker, bytes.as_slice().into()),
            id.into()
        );
        let child = symbols.freeze(worker);
        if let (
            SymbolSnapshot::Persistent { seed: old, .. },
            SymbolSnapshot::Persistent { seed: new, .. },
        ) = (parent.0.as_ref(), child.0.as_ref())
        {
            assert!(std::sync::Arc::ptr_eq(&old.0, &new.0));
        }
        assert_eq!(
            <&[u8]>::from(symbols.text(&child, 0.into())).as_ptr(),
            original
        );
        assert_eq!(
            symbols.find(&child, bytes.as_slice().into()),
            TextLookup::Found(id.into())
        );
        held.push(parent);
        parent = child;
    }
    assert_eq!(symbols.count(held.first().unwrap()), 1024.into());
    assert_eq!(symbols.count(&parent), 2048.into());
}

#[test]
fn a_slot_can_cross_the_compact_byte_boundary_while_earlier_slots_keep_their_exact_spelling() {
    use crate::lookup::types::SlotBounds;
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let prefix = vec![0x13; 65_535];
    let first = symbols.intern(&mut words, prefix.as_slice().into());
    assert!(matches!(
        words
            .own
            .as_ref()
            .expect("a write created the suffix")
            .boundaries,
        SlotBounds::Small(_)
    ));
    let second = symbols.reserve(&mut words, b"\0".as_slice().into());
    assert!(matches!(
        words
            .own
            .as_ref()
            .expect("a write created the suffix")
            .boundaries,
        SlotBounds::Full(_)
    ));
    let final_id = symbols.intern(&mut words, b"end".as_slice().into());
    let snapshot = symbols.freeze(words);
    assert_eq!(
        <&[u8]>::from(symbols.text(&snapshot, first)),
        prefix.as_slice()
    );
    assert_eq!(<&[u8]>::from(symbols.text(&snapshot, second)), b"\0");
    assert_eq!(
        symbols.find(&snapshot, b"\0".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        symbols.find(&snapshot, b"end".as_slice().into()),
        TextLookup::Found(final_id)
    );
}

#[test]
fn untouched_layers_share_the_original_prefix_until_an_actual_write() {
    let symbols = crate::factory::new(instrumentation::Off);
    let original = vocabulary();
    let mut writer = symbols.layer(&original);
    assert!(writer.own.is_none());
    assert_eq!(
        BodyMatch::from((&symbols.share(&writer), &original)),
        BodyMatch::Shared
    );
    assert!(writer.own.is_none());
    let name = TextBytes::from(b"new private word".as_slice());
    let assigned = symbols.intern(&mut writer, name);
    assert!(writer.own.is_some());
    assert_eq!(symbols.find(&writer, name), TextLookup::Found(assigned));
    assert_eq!(symbols.find(&original, name), TextLookup::Missing);
}

#[test]
fn clear_releases_oversized_suffix_and_preserves_subsequent_interning() {
    let symbols = crate::factory::new(instrumentation::Off);
    let base_dict = vocabulary();
    let base_count = symbols.count(&base_dict);
    let mut words = symbols.layer(&base_dict);
    for idx in 0_u32..10_000_u32 {
        let spelling = format!("giant_symbol_{idx:05}_padding");
        let _id = symbols.intern(&mut words, spelling.as_bytes().into());
    }
    assert!(words.own.is_some());
    symbols.clear(&mut words);
    assert!(
        words.own.is_none(),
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

#[test]
fn snapshot_and_restore_round_trips_empty_compact_wide_and_reserved() {
    let symbols = crate::factory::new(instrumentation::Off);
    let empty = FrozenDictionary::default();
    let empty_restored = symbols
        .restore_frozen(symbols.snapshot_frozen(&empty))
        .expect("restore empty");
    assert_eq!(symbols.count(&empty_restored), 0.into());

    // Compact with slot 0 reserved and duplicate spelling in ordinary slot.
    let mut compact_dict = symbols.layer(&FrozenDictionary::default());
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
    use super::types::{DictionaryBytes, SlotEndOffset};
    let symbols = crate::factory::new(instrumentation::Off);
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
    let recorder = instrumentation::recording::Recorder::default();
    let symbols = crate::factory::new(recorder.clone());
    let mut words = symbols.layer(&FrozenDictionary::default());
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
    let recorder = instrumentation::recording::Recorder::default();
    let symbols = crate::factory::new(recorder.clone());
    let dictionaries = symbols.clone();
    let mut words = dictionaries.layer(&FrozenDictionary::default());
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
    let recorder = instrumentation::recording::Recorder::default();
    let symbols = crate::factory::new(recorder.clone());
    let mut layer = symbols.layer(&FrozenDictionary::default());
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

/// Compare visible dictionary values, independent of buffer capacity or snapshot identity.
impl PartialEq for FrozenDictionary {
    fn eq(&self, other: &Self) -> bool {
        let observer = crate::factory::new(instrumentation::Off);
        observer.snapshot_frozen(self) == observer.snapshot_frozen(other)
    }
}
impl PartialEq for Dictionary {
    fn eq(&self, other: &Self) -> bool {
        let observer = crate::factory::new(instrumentation::Off);
        self.base == other.base
            && self.next == other.next
            && observer.share(self) == observer.share(other)
    }
}

fn check(service: &impl InternServicePort) {
    use super::types::{DictionaryBytes, SlotEndOffset};
    use crate::lookup::types::TextId;
    let empty = FrozenDictionary::default();
    let red = TextBytes::from(&b"red"[..]);
    let mut words = service.layer(&empty);
    assert_eq!(service.intern(&mut words, red), TextId::from(0));
    assert_eq!(service.reserve(&mut words, red), TextId::from(1));
    let ids = vec![TextId::from(0), TextId::from(2)];
    let mut assigned = Vec::new();
    assert_eq!(
        service.intern_all(&mut words, [Ok(b"red"), Ok(b"fox")], &mut assigned),
        Ok::<(), u8>(())
    );
    assert_eq!(assigned, ids);
    assert_eq!(
        service.intern_all(&mut words, [Err(9_u8), Ok(b"owe")], &mut assigned),
        Err(9_u8)
    );
    assert_eq!(assigned, ids);
    let snapshot = DictionarySnapshot {
        bytes: DictionaryBytes(b"redredfox".to_vec()),
        ends: vec![SlotEndOffset(3), SlotEndOffset(6), SlotEndOffset(9)],
        reserved: vec![1.into()],
    };
    let origin = vocabulary();
    let print = TextBytes::from(&b"print"[..]);
    assert_eq!(service.count(&origin), 5.into());
    assert_eq!(service.text(&origin, 3.into()), print);
    assert_eq!(service.find(&origin, print), TextLookup::Found(3.into()));
    let actual = service.share(&words);
    assert_eq!(service.snapshot_frozen(&actual), snapshot);
    assert_eq!(service.restore_frozen(snapshot.clone()), Ok(actual.clone()));
    let vacant = DictionarySnapshot {
        bytes: DictionaryBytes(vec![]),
        ends: vec![],
        reserved: vec![],
    };
    assert_eq!(
        service.restore_frozen(vacant),
        Ok(FrozenDictionary::default())
    );
    let invalid = DictionarySnapshot {
        ends: vec![SlotEndOffset(20)],
        ..snapshot
    };
    assert_eq!(
        service.restore_frozen(invalid),
        Err(DictionaryRestoreFault::InvalidBoundaries)
    );
    assert_eq!(service.layer(&origin).next, 5.into());
    assert_eq!(service.seeded(&origin).next, 5.into());
    let mut worker = service.seeded(&origin);
    assert_eq!(service.base(&worker), &empty);
    assert_eq!(service.share(&worker), origin);
    assert_eq!(service.freeze(words), actual);
    let file = service.layer(&origin);
    assert_eq!(service.freeze(file), origin);
    let expected = Dictionary {
        base: FrozenDictionary::default(),
        prefix: super::types::ReadPrefix::Base,
        own: None,
        next: 0.into(),
    };
    assert_ne!(worker, expected);
    service.clear(&mut worker);
    assert_eq!(worker, expected);
}

#[test]
fn layers_retain_slots_and_validate_restored_snapshots() {
    let kit = instrumentation::Off;
    let history = crate::history::factory::new(kit);
    let lookup = crate::lookup::factory::new(kit, history.clone());
    check(&super::factory::new(kit, history, lookup));
}

/// An alternative probe that recomputes membership through the public lookup contract.
#[derive(Clone)]
struct RecheckingReader<L> {
    inner: L,
    probes: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    snapshots: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl<L: LookupServicePort> LookupServicePort for RecheckingReader<L> {
    fn count<'a>(
        &self,
        words: impl Into<crate::lookup::types::DictionaryView<'a>>,
    ) -> crate::lookup::types::TextCount {
        self.inner.count(words)
    }
    fn find<'a>(
        &self,
        words: impl Into<crate::lookup::types::DictionaryView<'a>>,
        text: TextBytes<'_>,
    ) -> TextLookup {
        self.inner.find(words, text)
    }
    fn text<'a>(
        &self,
        words: impl Into<crate::lookup::types::DictionaryView<'a>>,
        id: crate::lookup::types::TextId,
    ) -> TextBytes<'a> {
        self.inner.text(words, id)
    }
}

impl<L: LookupServicePort> crate::probe::interface::ProbeServicePort for RecheckingReader<L> {
    fn probe(
        &self,
        words: crate::lookup::types::DictionaryView<'_>,
        text: TextBytes<'_>,
        hash: crate::lookup::types::SpellingHash,
    ) -> TextLookup {
        assert_eq!(hash, crate::lookup::types::SpellingHash::from(text));
        let counter = if words.next.is_some() {
            &self.probes
        } else {
            &self.snapshots
        };
        let _previous = counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.find(words, text)
    }
}

#[test]
fn writer_uses_injected_probe_for_misses_and_hits() {
    let kit = instrumentation::Off;
    let history = crate::history::factory::new(kit);
    let inner = crate::lookup::factory::new(kit, history.clone());
    let probes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::default());
    let snapshots = std::sync::Arc::new(std::sync::atomic::AtomicUsize::default());
    let reader = RecheckingReader {
        snapshots: std::sync::Arc::clone(&snapshots),
        inner,
        probes: std::sync::Arc::clone(&probes),
    };
    check(&super::factory::new(kit, history, reader));
    assert_eq!(probes.load(std::sync::atomic::Ordering::Relaxed), 3);
    assert_eq!(snapshots.load(std::sync::atomic::Ordering::Relaxed), 3);
}
