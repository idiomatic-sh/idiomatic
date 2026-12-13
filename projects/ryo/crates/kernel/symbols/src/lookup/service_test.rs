//! Read-only dictionary guarantees.

use super::interface::Lookup as _;
use super::service::same;
use super::types::{BodyMatch, FrozenDictionary, OrdinaryIndex, TextBytes, TextId, TextLookup};
use crate::intern::{
    interface::Intern as _,
    service::{freeze, share},
};
use crate::{Dictionaries as _, DictionaryFactory};

#[test]
fn same_is_shared_for_clones_and_separate_for_equal_freezes() {
    let make = || {
        let mut words =
            DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
        let _id = words.intern(b"text".as_slice().into());
        freeze(words)
    };
    let original = make();
    assert_eq!(same(&original, &original.clone()), BodyMatch::Shared);
    assert_eq!(same(&original, &make()), BodyMatch::Separate);
}

#[test]
fn text_at_or_above_count_is_the_empty_text() {
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let empty = words.intern(b"".as_slice().into());
    assert_eq!(words.find(b"".as_slice().into()), TextLookup::Found(empty));
    let check = |text: TextBytes<'_>| assert_eq!(text, b"".as_slice().into());
    check(words.text(empty));
    check(words.text(1.into()));
    check(freeze(words).text(u32::MAX.into()));
}

#[test]
fn find_never_adds() {
    let dict = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    assert_eq!(dict.find(b"missing".as_slice().into()), TextLookup::Missing);
    assert_eq!(dict.count(), 0.into());
}

#[test]
fn a_file_word_reads_back_as_its_text() {
    let mut file = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let text = b"local".as_slice().into();
    let id = file.intern(text);
    assert_eq!(file.text(id), text);
    assert_eq!(file.text(9.into()), b"".as_slice().into());

    let empty = b"".as_slice().into();
    let binary = b"\xff\0".as_slice().into();
    let first_empty = file.reserve(empty);
    let second_empty = file.reserve(empty);
    let raw = file.intern(binary);
    let last_empty = file.reserve(empty);
    assert_eq!(file.count(), 5.into());
    assert_ne!(first_empty, second_empty);
    let snapshot = share(&file);
    let mut fork = DictionaryFactory::new(instrumentation::Off).layer(&snapshot);
    for slot in [first_empty, second_empty, last_empty] {
        assert_eq!(fork.text(slot), empty);
    }
    assert_eq!(fork.text(raw), binary);
    assert_eq!(fork.reserve(binary), 5.into());
    assert_eq!(snapshot.count(), 5.into());
    assert_eq!(fork.count(), 6.into());
}

#[test]
fn retained_old_page_releases_future_spelling_storage() {
    use crate::lookup::types::SymbolSnapshot;
    let mut worker =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for ordinal in 0_u32..5 {
        let _id = worker.intern(ordinal.to_le_bytes().as_slice().into());
        drop(share(&worker));
    }
    let early = share(&worker);
    for ordinal in 5_u32..21 {
        let _id = worker.intern(ordinal.to_le_bytes().as_slice().into());
        drop(share(&worker));
    }
    let final_view = share(&worker);
    let SymbolSnapshot::Persistent { tail, .. } = final_view.0.as_ref() else {
        panic!("expected fragments");
    };
    let released = std::sync::Arc::downgrade(tail);
    drop(worker);
    drop(final_view);
    assert!(
        released.upgrade().is_none(),
        "a short retained view cannot pin a later spelling buffer"
    );
    assert_eq!(
        early.find(20_u32.to_le_bytes().as_slice().into()),
        TextLookup::Missing
    );
}
#[test]
fn concurrent_children_of_same_frontier_do_not_leak_words() {
    use std::sync::{Arc, Barrier};
    let mut initial =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for ordinal in 0_u32..75 {
        let _id = initial.intern(ordinal.to_le_bytes().as_slice().into());
        drop(share(&initial));
    }
    let root = freeze(initial);
    let gate = Arc::new(Barrier::new(8));
    let branches = std::thread::scope(|scope| {
        let handles: Vec<_> = (0_u32..8)
            .map(|branch| {
                let gate = Arc::clone(&gate);
                let root = &root;
                scope.spawn(move || {
                    let mut worker = DictionaryFactory::new(instrumentation::Off).layer(root);
                    let _arrival = gate.wait();
                    for edit in 0_u32..40 {
                        let word = 10_000 + 100 * branch + edit;
                        assert_eq!(
                            worker.intern(word.to_le_bytes().as_slice().into()),
                            (75 + edit).into()
                        );
                        drop(share(&worker));
                    }
                    freeze(worker)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    for (branch, frozen) in branches.iter().enumerate() {
        for who in 0_u32..8 {
            let word = 10_000 + 100 * who + 36;
            assert_eq!(
                frozen.find(word.to_le_bytes().as_slice().into()),
                if usize::try_from(who).unwrap() == branch {
                    TextLookup::Found(111.into())
                } else {
                    TextLookup::Missing
                }
            );
            assert_eq!(
                root.find(word.to_le_bytes().as_slice().into()),
                TextLookup::Missing
            );
        }
    }
}

/// Every retained branch has an independent ordinary-membership history, including nested forks.
#[test]
fn nested_branches_match_a_plain_reference_for_every_visible_word() {
    use crate::TextId;
    let mut base = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for number in 0_u32..80 {
        let _id = base.intern(number.to_le_bytes().as_slice().into());
        drop(share(&base));
    }
    let mut cases = vec![(
        freeze(base),
        (0..80).map(|x| (x, true)).collect::<Vec<(u32, bool)>>(),
    )];
    for turn in 0_u32..96 {
        let case_index = (usize::try_from(turn).unwrap() * 17 + 3) % cases.len();
        let (parent, prior) = &cases[case_index];
        let mut expected = prior.clone();
        let mut worker = DictionaryFactory::new(instrumentation::Off).layer(parent);
        for offset in 0..18 {
            // Overlapping sibling words, duplicate ordinary entries, and equal reserved spellings.
            let word = if offset % 5 == 0 {
                17
            } else {
                80 + ((turn * 13 + offset * 7) % 211)
            };
            let bytes = word.to_le_bytes();
            if offset % 4 == 0 {
                assert_eq!(
                    worker.reserve(bytes.as_slice().into()),
                    TextId::from(u32::try_from(expected.len()).unwrap())
                );
                expected.push((word, false));
            } else {
                let target = expected
                    .iter()
                    .position(|&(spelling, ordinary)| ordinary && spelling == word)
                    .unwrap_or_else(|| {
                        let ordinal = expected.len();
                        expected.push((word, true));
                        ordinal
                    });
                assert_eq!(
                    worker.intern(bytes.as_slice().into()),
                    TextId::from(u32::try_from(target).unwrap())
                );
            }
            if offset % 3 != 1 {
                drop(share(&worker));
            }
        }
        cases.push((freeze(worker), expected));
    }
    for (view, expected) in cases {
        for (id, &(word, _)) in expected.iter().enumerate() {
            assert_eq!(
                view.text(TextId::from(u32::try_from(id).unwrap())),
                word.to_le_bytes().as_slice().into()
            );
        }
        for word in 0_u32..310 {
            let answer = expected
                .iter()
                .position(|&(spelling, ordinary)| ordinary && spelling == word)
                .map_or(TextLookup::Missing, |id| {
                    TextLookup::Found(TextId::from(u32::try_from(id).unwrap()))
                });
            assert_eq!(view.find(word.to_le_bytes().as_slice().into()), answer);
        }
    }
}

#[test]
fn descendants_keep_both_initial_packed_indexes_without_indexing_parent_words() {
    use super::types::SymbolSnapshot;
    use std::sync::Arc;

    let mut base = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let first = base.intern(b"first".as_slice().into());
    let mut body = DictionaryFactory::new(instrumentation::Off).layer(&freeze(base));
    let hidden = body.reserve(b"reserved".as_slice().into());
    let later = body.intern(b"last".as_slice().into());
    let _second = body.intern(b"second ordinary".as_slice().into());
    let parent = freeze(body);
    assert!(matches!(parent.0.as_ref(), SymbolSnapshot::Paired { .. }));
    for name in [b"left".as_slice(), b"right"] {
        let mut child = DictionaryFactory::new(instrumentation::Off).layer(&parent);
        let new_id = child.intern(name.into());
        let frozen = freeze(child);
        let SymbolSnapshot::Persistent { seed, history, .. } = frozen.0.as_ref() else {
            panic!("an edited child retains the paired seed");
        };
        assert!(Arc::ptr_eq(&parent.0, &seed.0));
        assert!(history.members.node.is_none());
        let mut next = DictionaryFactory::new(instrumentation::Off).layer(&frozen);
        let _new = next.intern(b"next".as_slice().into());
        let next = freeze(next);
        let SymbolSnapshot::Persistent { seed: retained, .. } = next.0.as_ref() else {
            panic!("a later generation retains its fixed seed");
        };
        assert!(Arc::ptr_eq(&parent.0, &retained.0));
        assert_eq!(
            next.find(b"first".as_slice().into()),
            TextLookup::Found(first)
        );
        assert_eq!(
            next.find(b"last".as_slice().into()),
            TextLookup::Found(later)
        );
        assert_eq!(
            next.find(b"reserved".as_slice().into()),
            TextLookup::Missing
        );
        assert_eq!(
            <&[u8]>::from(next.text(hidden)).as_ptr(),
            <&[u8]>::from(parent.text(hidden)).as_ptr()
        );
        assert_eq!(next.find(name.into()), TextLookup::Found(new_id));
        assert_eq!(parent.find(name.into()), TextLookup::Missing);
    }
}

#[test]
fn ordinary_locators_promote_without_aliasing_bytes_or_reserved_ids() {
    let mut dict = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let reserved = dict.reserve(b"reserved".as_slice().into());
    let mut values: Vec<Vec<u8>> = (0_u32..254)
        .map(|ordinal| ordinal.to_le_bytes().to_vec())
        .collect();
    values.extend([
        vec![],
        vec![0],
        vec![0; 8],
        vec![0; 9],
        vec![0xff; 255],
        vec![0xff; 256],
    ]);
    let ids: Vec<_> = values
        .iter()
        .map(|word| dict.intern(word.as_slice().into()))
        .collect();
    let hidden = dict.reserve(b"never ordinary".as_slice().into());
    let view = freeze(dict);
    assert_eq!(
        view.find(b"reserved".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        view.find(b"never ordinary".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(<&[u8]>::from(view.text(reserved)), b"reserved");
    assert_eq!(<&[u8]>::from(view.text(hidden)), b"never ordinary");
    for (word, id) in values.iter().zip(&ids) {
        assert_eq!(view.find(word.as_slice().into()), TextLookup::Found(*id));
        assert_eq!(<&[u8]>::from(view.text(*id)), word.as_slice());
    }

    let mut huge = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let bytes = vec![0x80; 65_536];
    let first = huge.reserve(bytes.as_slice().into());
    let empty = huge.intern(b"".as_slice().into());
    let last = huge.intern(b"tail".as_slice().into());
    let sealed = freeze(huge);
    assert_eq!(<&[u8]>::from(sealed.text(first)), bytes.as_slice());
    assert_eq!(sealed.find(bytes.as_slice().into()), TextLookup::Missing);
    assert_eq!(sealed.find(b"".as_slice().into()), TextLookup::Found(empty));
    assert_eq!(
        sealed.find(b"tail".as_slice().into()),
        TextLookup::Found(last)
    );
}

#[test]
fn equal_lookup_hash_still_checks_every_byte_before_and_after_promotion() {
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let spellings = [
        b"".as_slice(),
        b"\0",
        b"abc\0",
        b"abcdefg",
        b"abcdefgh",
        b"abcdXefgh",
    ];
    let probes = [
        b"\x01".as_slice(),
        b"\0\0",
        b"abc",
        b"abcXefg",
        b"abcdXfgh",
        b"abcdYefgh",
    ];
    let ids = spellings.map(|word| words.intern(word.into()));
    let check = |dictionary: &crate::Dictionary<instrumentation::Off>| {
        for ((word, probe), id) in spellings.into_iter().zip(probes).zip(ids) {
            let forced = super::service::hash(word.into());
            assert_eq!(
                super::service::find_in_layer(dictionary, word.into(), forced),
                TextLookup::Found(id)
            );
            let result = super::service::find_in_layer(dictionary, probe.into(), forced);
            assert_eq!(result, TextLookup::Missing);
        }
    };
    check(&words);
    let _reserved = words.reserve(vec![0; 65_536].as_slice().into());
    let _ordinary = words.intern(b"promote".as_slice().into());
    check(&words);
}

#[test]
fn wide_membership_compares_every_position_through_and_beyond_the_two_chunk_ranges() {
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let _padding = words.reserve(vec![0x80; 65_536].as_slice().into());
    for length in 0..=66 {
        let mut word = vec![0xab; length];
        let id = words.intern(word.as_slice().into());
        let fingerprint = super::service::hash(word.as_slice().into());
        assert_eq!(
            super::service::find_in_layer(&words, word.as_slice().into(), fingerprint),
            TextLookup::Found(id)
        );
        for position in 0..length {
            let byte = word
                .get_mut(position)
                .expect("position is inside this spelling");
            *byte ^= 1;
            assert_eq!(
                super::service::find_in_layer(&words, word.as_slice().into(), fingerprint),
                TextLookup::Missing
            );
            if let Some(original) = word.get_mut(position) {
                *original ^= 1;
            }
        }
    }
}

#[test]
fn compact_growth_widens_once_before_relocating_unaddressable_slots() {
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for n in 0..=u8::MAX {
        let id = words.intern([n, 0xff].as_slice().into());
        assert_eq!(id, TextId::from(u32::from(n)));
    }
    let membership = words.own.as_ref().map(|slots| &slots.ordinary);
    assert!(matches!(membership, Some(OrdinaryIndex::Wide(_))));
    for n in 0..=u8::MAX {
        let id = TextId::from(u32::from(n));
        let key = [n, 0xff];
        assert_eq!(words.find(key.as_slice().into()), TextLookup::Found(id));
        assert_eq!(<&[u8]>::from(words.text(id)), key);
    }
}
