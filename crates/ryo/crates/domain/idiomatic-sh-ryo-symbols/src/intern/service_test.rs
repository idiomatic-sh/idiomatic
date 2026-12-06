//! Numbering and layer lifetime tests.

use super::interface::Intern as _;
use super::service::{base, checked_id, clear, freeze, layer, seeded, share};
use crate::Dictionary;
use crate::lookup::interface::Lookup as _;
use crate::lookup::service::same;
use crate::lookup::types::{BodyMatch, FrozenDictionary, TextBytes, TextLookup};

/// Spellings shared by two independent file layers.
fn vocabulary() -> FrozenDictionary {
    let mut words = layer(&FrozenDictionary::default());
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
    let mut file = layer(&vocabulary());
    assert_eq!(file.intern(b"eval".as_slice().into()), 4.into());
    assert_eq!(file.intern(b"".as_slice().into()), 0.into());
}

#[test]
fn a_file_text_is_coded_after_the_base_words_once() {
    let mut file = layer(&vocabulary());
    let text = b"new".as_slice().into();
    assert_eq!(file.intern(text), 5.into());
    assert_eq!(file.intern(text), 5.into());
}

#[test]
fn the_last_file_words_are_forgotten() {
    let mut file = layer(&vocabulary());
    let spelling = b"first".as_slice().into();
    let _id = file.intern(spelling);
    clear(&mut file);
    assert_eq!(file.find(spelling), TextLookup::Missing);
    assert_eq!(file.count(), 5.into());
}

#[test]
fn word_zero_is_the_empty_text() {
    let mut file = layer(&vocabulary());
    let empty = b"".as_slice().into();
    assert_eq!(file.text(0.into()), empty);
    assert_eq!(file.intern(empty), 0.into());
}

#[test]
fn the_base_texts_follow_the_fixed_names() {
    let mut file = layer(&vocabulary());
    assert_eq!(file.intern(b"print".as_slice().into()), 3.into());
    assert_eq!(file.intern(b"eval".as_slice().into()), 4.into());
}

#[test]
fn reserved_empty_text_differs_from_interned_empty_text() {
    let mut file = layer(&FrozenDictionary::default());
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
    for mut file in [layer(&frozen), layer(&frozen)] {
        assert_eq!(same(base(&file), &frozen), BodyMatch::Shared);
        assert_eq!(file.intern(b"print".as_slice().into()), 3.into());
    }
}

/// Verify visibility for equal ordinary and reserved slots after a snapshot.
fn snapshot_contract(snapshot: impl FnOnce(Dictionary) -> Dictionary) {
    let mut root = layer(&vocabulary());
    let reserved_text = b"reserved".as_slice().into();
    let reserved = root.reserve(reserved_text);
    let mut file = layer(&freeze(root));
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
    snapshot_contract(|words| layer(&freeze(words)));
}

#[test]
fn a_reserved_word_stays_reserved_across_share_and_seeded() {
    snapshot_contract(|words| {
        let copy = seeded(&share(&words));
        assert_eq!(u64::from(base(&copy).count()), 0);
        assert_eq!(copy.count(), words.count());
        copy
    });
}

#[test]
fn two_layers_give_one_id_to_different_own_texts() {
    let frozen = vocabulary();
    let mut first = layer(&frozen);
    let mut second = layer(&frozen);
    let id = first.intern(b"a".as_slice().into());
    assert_eq!(second.intern(b"b".as_slice().into()), id);
    assert_ne!(first.text(id), second.text(id));
}

#[test]
fn clear_gives_a_voided_id_to_another_text() {
    let mut file = layer(&vocabulary());
    let first = file.intern(b"old".as_slice().into());
    clear(&mut file);
    let id = file.intern(b"new".as_slice().into());
    assert_eq!(id, first);
    assert_eq!(file.text(id), b"new".as_slice().into());
}

#[test]
fn capacity_checked_before_append() {
    use super::types::SlotOperation;
    let max = u64::from(u32::MAX);
    for (operation, message) in [
        (SlotOperation::Intern, "word ID"),
        (SlotOperation::Reserve, "word id"),
    ] {
        assert_eq!(
            u32::from(checked_id((max - 7).into(), 6.into(), operation)),
            u32::MAX - 1
        );
        assert_eq!(
            u32::from(checked_id((max - 7).into(), 7.into(), operation)),
            u32::MAX
        );
        let panic = std::panic::catch_unwind(|| checked_id((max - 7).into(), 8.into(), operation))
            .unwrap_err();
        let text = panic.downcast_ref::<String>().unwrap();
        assert!(text.starts_with(message));
    }
}

#[test]
fn stream_keeps_prefix_on_error() {
    use core::cell::RefCell;
    let mut words = layer(&FrozenDictionary::default());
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

/// Every retained ID stays reachable with bounded run count and bounded total consolidation work.
#[test]
fn retained_snapshot_runs_advance_by_size_class() {
    use crate::lookup::types::{RunIndex, SymbolSnapshot, TextId};
    use std::sync::Arc;

    let mut worker = layer(&FrozenDictionary::default());
    let mut snapshots = Vec::new();
    let mut consolidated = 0;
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
            worker.own.ends.len(),
            1,
            "a new write cannot copy the shared prefix"
        );
        let frozen = share(&worker);
        assert_eq!(same(&share(&worker), &frozen), BodyMatch::Shared);
        if let SymbolSnapshot::Runs { runs, .. } = frozen.0.as_ref() {
            assert!(runs.len() <= 32);
            assert!(
                runs.array_windows::<2>()
                    .all(|[previous, next]| previous.count.0.ilog2() > next.count.0.ilog2())
            );
            let last = runs.last().unwrap();
            if matches!(last.index, RunIndex::Merged(_)) {
                consolidated += last.count.0;
            }
            if let Some(FrozenDictionary(earlier)) = snapshots.last()
                && let SymbolSnapshot::Runs { runs: prior, .. } = earlier.as_ref()
            {
                for (old_run, new_run) in prior.iter().zip(runs).take(runs.len() - 1) {
                    match (&old_run.index, &new_run.index) {
                        (RunIndex::Packed(x), RunIndex::Packed(y)) => assert!(Arc::ptr_eq(x, y)),
                        (RunIndex::Merged(x), RunIndex::Merged(y)) => assert!(Arc::ptr_eq(x, y)),
                        _ => panic!("an untouched run must retain its index"),
                    }
                }
            }
        }
        snapshots.push(frozen);
    }
    assert_eq!(
        consolidated, 4608,
        "the newest slot stays packed, leaving nine merged size classes with 512 slots each"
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

/// All children retain the same common index across several private carries and a reset.
#[test]
fn workers_share_one_index_at_the_common_seed_boundary() {
    use crate::lookup::types::{RunIndex, SymbolSnapshot};
    use std::sync::Arc;

    let mut owner = layer(&FrozenDictionary::default());
    for id in 0_u32..1023 {
        let _id = owner.intern(id.to_le_bytes().as_slice().into());
        let _view = share(&owner);
    }
    let seed = freeze(owner);
    let SymbolSnapshot::Runs { seed_index, .. } = seed.0.as_ref() else {
        panic!("a fragmented seed is needed for this boundary");
    };
    assert!(seed_index.get().is_none());
    let original = <&[u8]>::from(seed.text(1022.into())).as_ptr();
    let mut retained = Vec::new();
    for branch in 0_u32..16 {
        let mut worker = if branch.is_multiple_of(2) {
            layer(&seed)
        } else {
            seeded(&seed)
        };
        for edit in 0_u32..8 {
            let text = (1023 + 8 * branch + edit).to_le_bytes();
            let id = worker.intern(text.as_slice().into());
            let view = share(&worker);
            assert_eq!(view.find(text.as_slice().into()), TextLookup::Found(id));
            assert_eq!(<&[u8]>::from(view.text(1022.into())).as_ptr(), original);
            if branch == 0 {
                assert!(
                    seed_index.get().is_none(),
                    "a single descendant continues its parent's runs"
                );
            } else {
                let SymbolSnapshot::Runs {
                    seed: Some(common),
                    runs,
                    ..
                } = view.0.as_ref()
                else {
                    panic!("a sibling retains the immutable seed outside its local changes");
                };
                let (RunIndex::Merged(actual), RunIndex::Merged(expected)) =
                    (&common.index, &seed_index.get().unwrap().index)
                else {
                    panic!("siblings must share the same normalized seed index");
                };
                assert!(Arc::ptr_eq(actual, expected));
                assert!(runs.iter().all(|run| run.first.0 >= 1023));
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

    let mut owner = layer(&FrozenDictionary::default());
    for id in 0_u32..1024 {
        let _id = owner.intern(id.to_le_bytes().as_slice().into());
    }
    let mut parent = freeze(owner);
    let original = <&[u8]>::from(parent.text(0.into())).as_ptr();
    let mut held = Vec::new();
    for id in 1024_u32..2048 {
        let mut worker = if id.is_multiple_of(2) {
            layer(&parent)
        } else {
            seeded(&parent)
        };
        let bytes = id.to_le_bytes();
        assert_eq!(worker.intern(bytes.as_slice().into()), id.into());
        let child = freeze(worker);
        if let SymbolSnapshot::Runs {
            first_child,
            seed_index,
            ..
        } = parent.0.as_ref()
        {
            assert!(first_child.get().is_some());
            assert!(
                seed_index.get().is_none(),
                "a linear descent never normalizes its parent"
            );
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
