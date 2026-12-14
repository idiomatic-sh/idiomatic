//! Numbering and layer lifetime tests.

use super::interface::Intern as _;
use super::service::{base, checked_id, clear, freeze, restore_frozen, share, snapshot_frozen};
use super::types::{DictionaryRestoreFault, DictionarySnapshot};
use crate::Dictionary;
use crate::lookup::interface::Lookup as _;
use crate::lookup::service::same;
use crate::lookup::types::{BodyMatch, FrozenDictionary, TextBytes, TextLookup};
use crate::{Dictionaries as _, DictionaryFactory};

/// Spellings shared by two independent file layers.
fn vocabulary() -> FrozenDictionary {
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for text in [
        b"".as_slice(),
        b"next-token",
        b"matching-delimiter",
        b"print",
        b"eval",
        b"print",
    ] {
        let _id = words.intern(text.into());
    }
    freeze(words)
}

#[test]
fn a_base_text_keeps_its_base_code() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    assert_eq!(file.intern(b"eval".as_slice().into()), 4.into());
    assert_eq!(file.intern(b"".as_slice().into()), 0.into());
}

#[test]
fn a_file_text_is_coded_after_the_base_words_once() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    let text = b"new".as_slice().into();
    assert_eq!(file.intern(text), 5.into());
    assert_eq!(file.intern(text), 5.into());
}

#[test]
fn the_last_file_words_are_forgotten() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    let spelling = b"first".as_slice().into();
    let _id = file.intern(spelling);
    clear(&mut file);
    assert_eq!(file.find(spelling), TextLookup::Missing);
    assert_eq!(file.count(), 5.into());
}

#[test]
fn word_zero_is_the_empty_text() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    let empty = b"".as_slice().into();
    assert_eq!(file.text(0.into()), empty);
    assert_eq!(file.intern(empty), 0.into());
}

#[test]
fn the_base_texts_follow_the_fixed_names() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    assert_eq!(file.intern(b"print".as_slice().into()), 3.into());
    assert_eq!(file.intern(b"eval".as_slice().into()), 4.into());
}

#[test]
fn reserved_empty_text_differs_from_interned_empty_text() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let empty = TextBytes::from(b"".as_slice());
    let first = file.reserve(empty);
    let id = file.intern(empty);
    assert_ne!(id, first);
    assert_eq!(file.text(first), file.text(id));
    assert_eq!(file.find(empty), TextLookup::Found(id));
}

#[test]
fn numbers_below_the_frozen_count_are_the_same_in_every_layer() {
    let frozen = vocabulary();
    for mut file in [
        DictionaryFactory::new(instrumentation::Off).layer(&frozen),
        DictionaryFactory::new(instrumentation::Off).layer(&frozen),
    ] {
        assert_eq!(same(base(&file), &frozen), BodyMatch::Shared);
        assert_eq!(file.intern(b"print".as_slice().into()), 3.into());
    }
}

/// Verify visibility for equal ordinary and reserved slots after a snapshot.
fn snapshot_contract(
    snapshot: impl FnOnce(Dictionary<instrumentation::Off>) -> Dictionary<instrumentation::Off>,
) {
    let mut root = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    let reserved_text = b"reserved".as_slice().into();
    let reserved = root.reserve(reserved_text);
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&freeze(root));
    let additional = file.reserve(reserved_text);
    let new_text = b"ordinary".as_slice().into();
    let new = file.intern(new_text);
    let mut restored = snapshot(file);
    assert_eq!(restored.find(reserved_text), TextLookup::Missing);
    assert_eq!(restored.text(reserved), reserved_text);
    assert_eq!(restored.text(additional), reserved_text);
    assert_eq!(restored.find(new_text), TextLookup::Found(new));
    let ordinary = restored.intern(reserved_text);
    assert_ne!(ordinary, reserved);
    assert_ne!(ordinary, additional);
}

#[test]
fn a_reserved_word_stays_reserved_across_freeze_and_layer() {
    snapshot_contract(|words| DictionaryFactory::new(instrumentation::Off).layer(&freeze(words)));
}

#[test]
fn a_reserved_word_stays_reserved_across_share_and_seeded() {
    snapshot_contract(|words| {
        let copy = DictionaryFactory::new(instrumentation::Off).seeded(&share(&words));
        assert_eq!(u64::from(base(&copy).count()), 0);
        assert_eq!(copy.count(), words.count());
        copy
    });
}

#[test]
fn two_layers_give_one_id_to_different_own_texts() {
    let frozen = vocabulary();
    let mut first = DictionaryFactory::new(instrumentation::Off).layer(&frozen);
    let mut second = DictionaryFactory::new(instrumentation::Off).layer(&frozen);
    let id = first.intern(b"a".as_slice().into());
    assert_eq!(second.intern(b"b".as_slice().into()), id);
    assert_ne!(first.text(id), second.text(id));
}

#[test]
fn clear_gives_a_voided_id_to_another_text() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    let first = file.intern(b"old".as_slice().into());
    clear(&mut file);
    let id = file.intern(b"new".as_slice().into());
    assert_eq!(id, first);
    assert_eq!(file.text(id), b"new".as_slice().into());
}

#[test]
fn capacity_checked_before_append() {
    use crate::intern::types::SlotOperation;
    let max = u64::from(u32::MAX);
    for (operation, message) in [
        (SlotOperation::Intern, "word ID"),
        (SlotOperation::Reserve, "word id"),
    ] {
        assert_eq!(
            u32::from(checked_id((max - 1).into(), operation)),
            u32::MAX - 1
        );
        assert_eq!(u32::from(checked_id(max.into(), operation)), u32::MAX);
        let panic =
            std::panic::catch_unwind(|| checked_id((max + 1).into(), operation)).unwrap_err();
        let text = panic.downcast_ref::<String>().unwrap();
        assert!(text.starts_with(message));
    }
}

/// A full dictionary can still serve existing names, but neither kind of insertion may mutate it.
#[test]
fn exhaustion_rejects_new_slots_before_mutation() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let mut words = DictionaryFactory::new(instrumentation::Off).layer(&vocabulary());
    let existing = words.intern(b"print".as_slice().into());
    let missing = TextBytes::from(b"overflow".as_slice());
    for end in [u64::from(u32::MAX) + 1, u64::MAX] {
        words.next = end.into();
        assert_eq!(words.intern(b"print".as_slice().into()), existing);
        let _intern = catch_unwind(AssertUnwindSafe(|| words.intern(missing)))
            .expect_err("intern must reject an exhausted dictionary");
        let _reserve = catch_unwind(AssertUnwindSafe(|| words.reserve(missing)))
            .expect_err("reserve must reject an exhausted dictionary");
        assert_eq!(words.count(), end.into());
        assert!(words.own.is_none(), "overflow allocated a writable suffix");
        assert_eq!(words.find(missing), TextLookup::Missing);
    }
}

#[test]
fn stream_keeps_prefix_on_error() {
    use core::cell::RefCell;
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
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
    let result = words.intern_all(input, |id| {
        events.borrow_mut().push("emit");
        ids.push(u32::from(id));
    });
    assert_eq!(result, Err(3));
    assert_eq!(ids, [0, 0]);
    assert_eq!(*events.borrow(), ["poll", "emit", "poll", "emit", "poll"]);
    let mut empty = Vec::new();
    words
        .intern_all(Vec::<Result<Vec<u8>, u8>>::new(), |id| empty.push(id))
        .unwrap();
    assert_eq!(empty, []);
}

/// Retained versions share membership roots and expose only their own visible IDs.
#[test]
fn retained_snapshots_share_pages_and_limit_visible_ids() {
    use crate::lookup::types::{SymbolSnapshot, TextId};
    use std::sync::Arc;

    let mut worker =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let mut snapshots: Vec<FrozenDictionary> = Vec::new();
    let mut sealed_transitions = 0_usize;
    for id in 0_u32..1024 {
        let bytes = id.to_le_bytes();
        let text = TextBytes::from(bytes.as_slice());
        let actual = if id.is_multiple_of(7) {
            worker.reserve(text)
        } else {
            worker.intern(text)
        };
        assert_eq!(actual, TextId::from(id));
        assert_eq!(
            crate::lookup::service::boundary_count(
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
        let frozen = share(&worker);
        assert_eq!(same(&share(&worker), &frozen), BodyMatch::Shared);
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
            assert_eq!(snapshot.text(TextId::from(id)), expected);
            let lookup = if id.is_multiple_of(7) {
                TextLookup::Missing
            } else {
                TextLookup::Found(TextId::from(id))
            };
            assert_eq!(snapshot.find(expected), lookup);
        }
        assert_eq!(
            snapshot.find((n + 1).to_le_bytes().as_slice().into()),
            TextLookup::Missing
        );
    }
}

/// All children retain the same common index across several private writes and a reset.
#[test]
fn workers_share_one_index_at_the_common_seed_boundary() {
    use crate::lookup::types::SymbolSnapshot;

    let mut owner =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for id in 0_u32..1023 {
        let _id = owner.intern(id.to_le_bytes().as_slice().into());
        let _view = share(&owner);
    }
    let seed = freeze(owner);
    let SymbolSnapshot::Persistent {
        history: seed_history,
        ..
    } = seed.0.as_ref()
    else {
        panic!("fragmented seed");
    };
    let original = <&[u8]>::from(seed.text(1022.into())).as_ptr();
    let mut retained = Vec::new();
    for branch in 0_u32..16 {
        let mut worker = if branch.is_multiple_of(2) {
            DictionaryFactory::new(instrumentation::Off).layer(&seed)
        } else {
            DictionaryFactory::new(instrumentation::Off).seeded(&seed)
        };
        for edit in 0_u32..8 {
            let text = (1023 + 8 * branch + edit).to_le_bytes();
            let id = worker.intern(text.as_slice().into());
            let view = share(&worker);
            assert_eq!(view.find(text.as_slice().into()), TextLookup::Found(id));
            assert_eq!(<&[u8]>::from(view.text(1022.into())).as_ptr(), original);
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
        clear(&mut worker);
        assert_eq!(
            u64::from(worker.count()),
            if branch.is_multiple_of(2) { 1023 } else { 0 }
        );
    }
    for (offset, view) in retained.iter().enumerate() {
        let branch = u32::try_from(offset / 8).unwrap();
        let other = (1023 + ((branch + 1) % 16) * 8).to_le_bytes();
        assert_eq!(view.find(other.as_slice().into()), TextLookup::Missing);
    }
}

/// Repeatedly forking a single child advances the existing size classes instead of indexing its ancestors.
#[test]
fn successive_single_child_layers_keep_the_parent_indexes() {
    use crate::lookup::types::SymbolSnapshot;

    let mut owner =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for id in 0_u32..1024 {
        let _id = owner.intern(id.to_le_bytes().as_slice().into());
    }
    let mut parent = freeze(owner);
    let original = <&[u8]>::from(parent.text(0.into())).as_ptr();
    let mut held = Vec::new();
    for id in 1024_u32..2048 {
        let mut worker = if id.is_multiple_of(2) {
            DictionaryFactory::new(instrumentation::Off).layer(&parent)
        } else {
            DictionaryFactory::new(instrumentation::Off).seeded(&parent)
        };
        let bytes = id.to_le_bytes();
        assert_eq!(worker.intern(bytes.as_slice().into()), id.into());
        let child = freeze(worker);
        if let (
            SymbolSnapshot::Persistent { seed: old, .. },
            SymbolSnapshot::Persistent { seed: new, .. },
        ) = (parent.0.as_ref(), child.0.as_ref())
        {
            assert!(std::sync::Arc::ptr_eq(&old.0, &new.0));
        }
        assert_eq!(<&[u8]>::from(child.text(0.into())).as_ptr(), original);
        assert_eq!(
            child.find(bytes.as_slice().into()),
            TextLookup::Found(id.into())
        );
        held.push(parent);
        parent = child;
    }
    assert_eq!(held.first().unwrap().count(), 1024.into());
    assert_eq!(parent.count(), 2048.into());
}

#[test]
fn a_slot_can_cross_the_compact_byte_boundary_while_earlier_slots_keep_their_exact_spelling() {
    use crate::lookup::types::SlotBounds;
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let prefix = vec![0x13; 65_535];
    let first = words.intern(prefix.as_slice().into());
    assert!(matches!(
        words
            .own
            .as_ref()
            .expect("a write created the suffix")
            .boundaries,
        SlotBounds::Small(_)
    ));
    let second = words.reserve(b"\0".as_slice().into());
    assert!(matches!(
        words
            .own
            .as_ref()
            .expect("a write created the suffix")
            .boundaries,
        SlotBounds::Full(_)
    ));
    let final_id = words.intern(b"end".as_slice().into());
    let snapshot = freeze(words);
    assert_eq!(<&[u8]>::from(snapshot.text(first)), prefix.as_slice());
    assert_eq!(<&[u8]>::from(snapshot.text(second)), b"\0");
    assert_eq!(snapshot.find(b"\0".as_slice().into()), TextLookup::Missing);
    assert_eq!(
        snapshot.find(b"end".as_slice().into()),
        TextLookup::Found(final_id)
    );
}

#[test]
fn untouched_layers_share_the_original_prefix_until_an_actual_write() {
    let original = vocabulary();
    let mut writer = DictionaryFactory::new(instrumentation::Off).layer(&original);
    assert!(writer.own.is_none());
    assert_eq!(same(&share(&writer), &original), BodyMatch::Shared);
    assert!(writer.own.is_none());
    let name = TextBytes::from(b"new private word".as_slice());
    let assigned = writer.intern(name);
    assert!(writer.own.is_some());
    assert_eq!(writer.find(name), TextLookup::Found(assigned));
    assert_eq!(original.find(name), TextLookup::Missing);
}

#[test]
fn clear_releases_oversized_suffix_and_preserves_subsequent_interning() {
    let base_dict = vocabulary();
    let base_count = base_dict.count();
    let mut words = DictionaryFactory::new(instrumentation::Off).layer(&base_dict);
    for idx in 0_u32..10_000_u32 {
        let spelling = format!("giant_symbol_{idx:05}_padding");
        let _id = words.intern(spelling.as_bytes().into());
    }
    assert!(words.own.is_some());
    clear(&mut words);
    assert!(
        words.own.is_none(),
        "oversized suffix must be released on clear instead of staying ratcheted"
    );
    assert_eq!(words.count(), base_count);
    let fresh = TextBytes::from(b"next_file_word".as_slice());
    let id = words.intern(fresh);
    assert_eq!(words.find(fresh), TextLookup::Found(id));
    assert_eq!(words.text(id), fresh);
    assert_eq!(
        words.find(b"print".as_slice().into()),
        TextLookup::Found(3.into())
    );
}

#[test]
fn snapshot_and_restore_round_trips_empty_compact_wide_and_reserved() {
    let empty = FrozenDictionary::default();
    let empty_restored = restore_frozen(snapshot_frozen(&empty)).expect("restore empty");
    assert_eq!(empty_restored.count(), 0.into());

    // Compact with slot 0 reserved and duplicate spelling in ordinary slot.
    let mut compact_dict =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let reserved_empty = compact_dict.reserve(b"".as_slice().into());
    let ordinary_empty = compact_dict.intern(b"".as_slice().into());
    let reserved_only = compact_dict.reserve(b"ghost".as_slice().into());
    let alpha = compact_dict.intern(b"alpha".as_slice().into());
    let compact_frozen = freeze(compact_dict);
    let compact_restored =
        restore_frozen(snapshot_frozen(&compact_frozen)).expect("restore compact");
    assert_eq!(compact_restored.count(), compact_frozen.count());
    assert_eq!(compact_restored.text(reserved_empty), b"".as_slice().into());
    assert_eq!(
        compact_restored.find(b"".as_slice().into()),
        TextLookup::Found(ordinary_empty)
    );
    assert_eq!(
        compact_restored.text(reserved_only),
        b"ghost".as_slice().into()
    );
    assert_eq!(
        compact_restored.find(b"ghost".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        compact_restored.find(b"alpha".as_slice().into()),
        TextLookup::Found(alpha)
    );

    // Wide + Paired + Persistent multi-layer snapshot round-trip.
    let mut wide_dict = DictionaryFactory::new(instrumentation::Off).layer(&compact_restored);
    for idx in 0_u32..400_u32 {
        let word = format!("wide_word_{idx:04}");
        let _id = wide_dict.intern(word.as_bytes().into());
    }
    let long_word = vec![b'x'; 300_usize];
    let long_id = wide_dict.intern(long_word.as_slice().into());
    let mid = freeze(wide_dict);
    let mut layer2 = DictionaryFactory::new(instrumentation::Off).layer(&mid);
    let extra = layer2.intern(b"layered_extra".as_slice().into());
    let final_frozen = freeze(layer2);
    let restored = restore_frozen(snapshot_frozen(&final_frozen)).expect("restore wide");
    assert_eq!(restored.count(), final_frozen.count());
    assert_eq!(
        restored.find(long_word.as_slice().into()),
        TextLookup::Found(long_id)
    );
    assert_eq!(
        restored.find(b"layered_extra".as_slice().into()),
        TextLookup::Found(extra)
    );
    for raw in 0_u32..u32::try_from(u64::from(final_frozen.count())).expect("slot count") {
        let id = raw.into();
        let spelling = final_frozen.text(id);
        assert_eq!(restored.text(id), spelling);
        assert_eq!(restored.find(spelling), final_frozen.find(spelling));
    }
}

#[test]
fn restore_frozen_rejects_corrupted_snapshots() {
    use super::types::{DictionaryBytes, SlotEndOffset};
    let make_ends = |raw: &[u32]| raw.iter().copied().map(SlotEndOffset).collect();
    assert_eq!(
        restore_frozen(DictionarySnapshot {
            bytes: DictionaryBytes(b"abc".to_vec()),
            ends: vec![],
            reserved: vec![],
        })
        .unwrap_err(),
        DictionaryRestoreFault::InvalidBoundaries
    );
    assert_eq!(
        restore_frozen(DictionarySnapshot {
            bytes: DictionaryBytes(b"abcd".to_vec()),
            ends: make_ends(&[3, 2]),
            reserved: vec![],
        })
        .unwrap_err(),
        DictionaryRestoreFault::InvalidBoundaries
    );
    assert_eq!(
        restore_frozen(DictionarySnapshot {
            bytes: DictionaryBytes(b"abcd".to_vec()),
            ends: make_ends(&[2, 3]),
            reserved: vec![],
        })
        .unwrap_err(),
        DictionaryRestoreFault::InvalidBoundaries
    );
    assert_eq!(
        restore_frozen(DictionarySnapshot {
            bytes: DictionaryBytes(b"abcd".to_vec()),
            ends: make_ends(&[2, 4]),
            reserved: vec![2.into()],
        })
        .unwrap_err(),
        DictionaryRestoreFault::InvalidReservedSlot
    );
    assert_eq!(
        restore_frozen(DictionarySnapshot {
            bytes: DictionaryBytes(b"abcd".to_vec()),
            ends: make_ends(&[2, 4]),
            reserved: vec![1.into(), 0.into()],
        })
        .unwrap_err(),
        DictionaryRestoreFault::InvalidReservedSlot
    );
    assert_eq!(
        restore_frozen(DictionarySnapshot {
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
    let mut words = DictionaryFactory::new(recorder.clone()).layer(&FrozenDictionary::default());
    let name = TextBytes::from(&b"one"[..]);
    assert_eq!(words.find(name), TextLookup::Missing);
    assert_eq!(words.intern(name), 0.into());
    assert_eq!(words.intern(name), 0.into());
    assert_eq!(words.find(name), TextLookup::Found(0.into()));
    assert_eq!(words.text(0.into()), name);
    let snapshot = recorder.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["symbols.intern"].calls, 2);
    assert_eq!(points["symbols.find"].calls, 2);
}

#[test]
fn seeded_worker_uses_the_same_recorder_and_owns_its_suffix() {
    let recorder = instrumentation::recording::Recorder::default();
    let dictionaries = DictionaryFactory::new(recorder.clone());
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let known = TextBytes::from(&b"known"[..]);
    let appended = TextBytes::from(&b"appended"[..]);
    let id = words.intern(known);
    let seed = freeze(words);
    let worker_id = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut worker = dictionaries.seeded(&seed);
                assert_eq!(worker.find(known), TextLookup::Found(id));
                assert_ne!(worker.intern(appended), id);
                clear(&mut worker);
                assert_eq!(worker.find(known), TextLookup::Missing);
                std::thread::current().id()
            })
            .join()
            .expect("worker")
    });
    assert_eq!(seed.find(appended), TextLookup::Missing);
    let snapshot = recorder.snapshot().expect("closed spans");
    let worker = &snapshot.threads[&worker_id].points;
    assert_eq!(worker["symbols.intern"].calls, 1);
    assert_eq!(worker["symbols.find"].calls, 2);
    let owner = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(owner["symbols.intern"].calls, 1);
}
