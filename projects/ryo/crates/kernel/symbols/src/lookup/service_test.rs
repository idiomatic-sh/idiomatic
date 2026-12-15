//! Read-only dictionary guarantees.

use super::types::{BodyMatch, FrozenDictionary, OrdinaryIndex, TextBytes, TextId, TextLookup};
use crate::intern::interface::InternServicePort as _;
use crate::lookup::interface::LookupServicePort;

#[test]
fn same_is_shared_for_clones_and_separate_for_equal_freezes() {
    let symbols = crate::factory::new(instrumentation::Off);
    let make = || {
        let mut words = symbols.layer(&FrozenDictionary::default());
        let _id = symbols.intern(&mut words, b"text".as_slice().into());
        symbols.freeze(words)
    };
    let original = make();
    assert_eq!(
        BodyMatch::from((&original, &original.clone())),
        BodyMatch::Shared
    );
    assert_eq!(BodyMatch::from((&original, &make())), BodyMatch::Separate);
}

#[test]
fn text_at_or_above_count_is_the_empty_text() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let empty = symbols.intern(&mut words, b"".as_slice().into());
    assert_eq!(
        symbols.find(&words, b"".as_slice().into()),
        TextLookup::Found(empty)
    );
    let check = |text: TextBytes<'_>| assert_eq!(text, b"".as_slice().into());
    check(symbols.text(&words, empty));
    check(symbols.text(&words, 1.into()));
    check(symbols.text(&symbols.freeze(words), u32::MAX.into()));
}

#[test]
fn find_never_adds() {
    let symbols = crate::factory::new(instrumentation::Off);
    let dict = symbols.layer(&FrozenDictionary::default());
    assert_eq!(
        symbols.find(&dict, b"missing".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(symbols.count(&dict), 0.into());
}

#[test]
fn a_file_word_reads_back_as_its_text() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut file = symbols.layer(&FrozenDictionary::default());
    let text = b"local".as_slice().into();
    let id = symbols.intern(&mut file, text);
    assert_eq!(symbols.text(&file, id), text);
    assert_eq!(symbols.text(&file, 9.into()), b"".as_slice().into());

    let empty = b"".as_slice().into();
    let binary = b"\xff\0".as_slice().into();
    let first_empty = symbols.reserve(&mut file, empty);
    let second_empty = symbols.reserve(&mut file, empty);
    let raw = symbols.intern(&mut file, binary);
    let last_empty = symbols.reserve(&mut file, empty);
    assert_eq!(symbols.count(&file), 5.into());
    assert_ne!(first_empty, second_empty);
    let snapshot = symbols.share(&file);
    let mut fork = symbols.layer(&snapshot);
    for slot in [first_empty, second_empty, last_empty] {
        assert_eq!(symbols.text(&fork, slot), empty);
    }
    assert_eq!(symbols.text(&fork, raw), binary);
    assert_eq!(symbols.reserve(&mut fork, binary), 5.into());
    assert_eq!(symbols.count(&snapshot), 5.into());
    assert_eq!(symbols.count(&fork), 6.into());
}

#[test]
fn retained_old_page_releases_future_spelling_storage() {
    use crate::lookup::types::SymbolSnapshot;
    let symbols = crate::factory::new(instrumentation::Off);
    let mut worker = symbols.layer(&FrozenDictionary::default());
    for ordinal in 0_u32..5 {
        let _id = symbols.intern(&mut worker, ordinal.to_le_bytes().as_slice().into());
        drop(symbols.share(&worker));
    }
    let early = symbols.share(&worker);
    for ordinal in 5_u32..21 {
        let _id = symbols.intern(&mut worker, ordinal.to_le_bytes().as_slice().into());
        drop(symbols.share(&worker));
    }
    let final_view = symbols.share(&worker);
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
        symbols.find(&early, 20_u32.to_le_bytes().as_slice().into()),
        TextLookup::Missing
    );
}
#[test]
fn concurrent_children_of_same_frontier_do_not_leak_words() {
    use std::sync::{Arc, Barrier};
    let symbols = crate::factory::new(instrumentation::Off);
    let mut initial = symbols.layer(&FrozenDictionary::default());
    for ordinal in 0_u32..75 {
        let _id = symbols.intern(&mut initial, ordinal.to_le_bytes().as_slice().into());
        drop(symbols.share(&initial));
    }
    let root = symbols.freeze(initial);
    let gate = Arc::new(Barrier::new(8));
    let branches = std::thread::scope(|scope| {
        let handles: Vec<_> = (0_u32..8)
            .map(|branch| {
                let gate = Arc::clone(&gate);
                let root = &root;
                let symbols = &symbols;
                scope.spawn(move || {
                    let mut worker = symbols.layer(root);
                    let _arrival = gate.wait();
                    for edit in 0_u32..40 {
                        let word = 10_000 + 100 * branch + edit;
                        assert_eq!(
                            symbols.intern(&mut worker, word.to_le_bytes().as_slice().into()),
                            (75 + edit).into()
                        );
                        drop(symbols.share(&worker));
                    }
                    symbols.freeze(worker)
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
                symbols.find(frozen, word.to_le_bytes().as_slice().into()),
                if usize::try_from(who).unwrap() == branch {
                    TextLookup::Found(111.into())
                } else {
                    TextLookup::Missing
                }
            );
            assert_eq!(
                symbols.find(&root, word.to_le_bytes().as_slice().into()),
                TextLookup::Missing
            );
        }
    }
}

/// Every retained branch has an independent ordinary-membership history, including nested forks.
#[test]
fn nested_branches_match_a_plain_reference_for_every_visible_word() {
    use crate::lookup::types::TextId;
    let symbols = crate::factory::new(instrumentation::Off);
    let mut base = symbols.layer(&FrozenDictionary::default());
    for number in 0_u32..80 {
        let _id = symbols.intern(&mut base, number.to_le_bytes().as_slice().into());
        drop(symbols.share(&base));
    }
    let mut cases = vec![(
        symbols.freeze(base),
        (0..80).map(|x| (x, true)).collect::<Vec<(u32, bool)>>(),
    )];
    for turn in 0_u32..96 {
        let case_index = (usize::try_from(turn).unwrap() * 17 + 3) % cases.len();
        let (parent, prior) = &cases[case_index];
        let mut expected = prior.clone();
        let mut worker = symbols.layer(parent);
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
                    symbols.reserve(&mut worker, bytes.as_slice().into()),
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
                    symbols.intern(&mut worker, bytes.as_slice().into()),
                    TextId::from(u32::try_from(target).unwrap())
                );
            }
            if offset % 3 != 1 {
                drop(symbols.share(&worker));
            }
        }
        cases.push((symbols.freeze(worker), expected));
    }
    for (view, expected) in cases {
        for (id, &(word, _)) in expected.iter().enumerate() {
            assert_eq!(
                symbols.text(&view, TextId::from(u32::try_from(id).unwrap())),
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
            assert_eq!(
                symbols.find(&view, word.to_le_bytes().as_slice().into()),
                answer
            );
        }
    }
}

#[test]
fn descendants_keep_both_initial_packed_indexes_without_indexing_parent_words() {
    use super::types::SymbolSnapshot;
    use std::sync::Arc;
    let symbols = crate::factory::new(instrumentation::Off);

    let mut base = symbols.layer(&FrozenDictionary::default());
    let first = symbols.intern(&mut base, b"first".as_slice().into());
    let mut body = symbols.layer(&symbols.freeze(base));
    let hidden = symbols.reserve(&mut body, b"reserved".as_slice().into());
    let later = symbols.intern(&mut body, b"last".as_slice().into());
    let _second = symbols.intern(&mut body, b"second ordinary".as_slice().into());
    let parent = symbols.freeze(body);
    assert!(matches!(parent.0.as_ref(), SymbolSnapshot::Paired { .. }));
    for name in [b"left".as_slice(), b"right"] {
        let mut child = symbols.layer(&parent);
        let new_id = symbols.intern(&mut child, name.into());
        let frozen = symbols.freeze(child);
        let SymbolSnapshot::Persistent { seed, history, .. } = frozen.0.as_ref() else {
            panic!("an edited child retains the paired seed");
        };
        assert!(Arc::ptr_eq(&parent.0, &seed.0));
        assert!(history.members.node.is_none());
        let mut next = symbols.layer(&frozen);
        let _new = symbols.intern(&mut next, b"next".as_slice().into());
        let next = symbols.freeze(next);
        let SymbolSnapshot::Persistent { seed: retained, .. } = next.0.as_ref() else {
            panic!("a later generation retains its fixed seed");
        };
        assert!(Arc::ptr_eq(&parent.0, &retained.0));
        assert_eq!(
            symbols.find(&next, b"first".as_slice().into()),
            TextLookup::Found(first)
        );
        assert_eq!(
            symbols.find(&next, b"last".as_slice().into()),
            TextLookup::Found(later)
        );
        assert_eq!(
            symbols.find(&next, b"reserved".as_slice().into()),
            TextLookup::Missing
        );
        assert_eq!(
            <&[u8]>::from(symbols.text(&next, hidden)).as_ptr(),
            <&[u8]>::from(symbols.text(&parent, hidden)).as_ptr()
        );
        assert_eq!(symbols.find(&next, name.into()), TextLookup::Found(new_id));
        assert_eq!(symbols.find(&parent, name.into()), TextLookup::Missing);
    }
}

#[test]
fn ordinary_locators_promote_without_aliasing_bytes_or_reserved_ids() {
    let symbols = crate::factory::new(instrumentation::Off);
    let mut dict = symbols.layer(&FrozenDictionary::default());
    let reserved = symbols.reserve(&mut dict, b"reserved".as_slice().into());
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
        .map(|word| symbols.intern(&mut dict, word.as_slice().into()))
        .collect();
    let hidden = symbols.reserve(&mut dict, b"never ordinary".as_slice().into());
    let view = symbols.freeze(dict);
    assert_eq!(
        symbols.find(&view, b"reserved".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        symbols.find(&view, b"never ordinary".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(<&[u8]>::from(symbols.text(&view, reserved)), b"reserved");
    assert_eq!(
        <&[u8]>::from(symbols.text(&view, hidden)),
        b"never ordinary"
    );
    for (word, id) in values.iter().zip(&ids) {
        assert_eq!(
            symbols.find(&view, word.as_slice().into()),
            TextLookup::Found(*id)
        );
        assert_eq!(<&[u8]>::from(symbols.text(&view, *id)), word.as_slice());
    }

    let mut huge = symbols.layer(&FrozenDictionary::default());
    let bytes = vec![0x80; 65_536];
    let first = symbols.reserve(&mut huge, bytes.as_slice().into());
    let empty = symbols.intern(&mut huge, b"".as_slice().into());
    let last = symbols.intern(&mut huge, b"tail".as_slice().into());
    let sealed = symbols.freeze(huge);
    assert_eq!(
        <&[u8]>::from(symbols.text(&sealed, first)),
        bytes.as_slice()
    );
    assert_eq!(
        symbols.find(&sealed, bytes.as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        symbols.find(&sealed, b"".as_slice().into()),
        TextLookup::Found(empty)
    );
    assert_eq!(
        symbols.find(&sealed, b"tail".as_slice().into()),
        TextLookup::Found(last)
    );
}

#[test]
fn equal_lookup_hash_still_checks_every_byte_before_and_after_promotion() {
    use crate::probe::interface::ProbeServicePort as _;
    let lookup = super::factory::new(
        instrumentation::Off,
        crate::history::factory::new(instrumentation::Off),
    );
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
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
    let ids = spellings.map(|word| symbols.intern(&mut words, word.into()));
    let check = |dictionary: &crate::intern::types::Dictionary| {
        for ((word, probe), id) in spellings.into_iter().zip(probes).zip(ids) {
            let forced = super::types::SpellingHash::from(TextBytes::from(word));
            assert_eq!(
                lookup.probe(dictionary.into(), word.into(), forced),
                TextLookup::Found(id)
            );
            let result = lookup.probe(dictionary.into(), probe.into(), forced);
            assert_eq!(result, TextLookup::Missing);
        }
    };
    check(&words);
    let _reserved = symbols.reserve(&mut words, vec![0; 65_536].as_slice().into());
    let _ordinary = symbols.intern(&mut words, b"promote".as_slice().into());
    check(&words);
}

#[test]
fn wide_membership_compares_every_position_through_and_beyond_the_two_chunk_ranges() {
    use crate::probe::interface::ProbeServicePort as _;
    let lookup = super::factory::new(
        instrumentation::Off,
        crate::history::factory::new(instrumentation::Off),
    );
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let _padding = symbols.reserve(&mut words, vec![0x80; 65_536].as_slice().into());
    for length in 0..=66 {
        let mut word = vec![0xab; length];
        let id = symbols.intern(&mut words, word.as_slice().into());
        let fingerprint = super::types::SpellingHash::from(TextBytes::from(word.as_slice()));
        assert_eq!(
            lookup.probe((&words).into(), word.as_slice().into(), fingerprint),
            TextLookup::Found(id)
        );
        for position in 0..length {
            let byte = word
                .get_mut(position)
                .expect("position is inside this spelling");
            *byte ^= 1;
            assert_eq!(
                lookup.probe((&words).into(), word.as_slice().into(), fingerprint),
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
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    for n in 0..=u8::MAX {
        let id = symbols.intern(&mut words, [n, 0xff].as_slice().into());
        assert_eq!(id, TextId::from(u32::from(n)));
    }
    let membership = words.own.as_ref().map(|slots| &slots.ordinary);
    assert!(matches!(membership, Some(OrdinaryIndex::Wide(_))));
    for n in 0..=u8::MAX {
        let id = TextId::from(u32::from(n));
        let key = [n, 0xff];
        assert_eq!(
            symbols.find(&words, key.as_slice().into()),
            TextLookup::Found(id)
        );
        assert_eq!(<&[u8]>::from(symbols.text(&words, id)), key);
    }
}

fn check(service: &(impl LookupServicePort + crate::probe::interface::ProbeServicePort)) {
    use super::types::SpellingHash;
    let symbols = crate::factory::new(instrumentation::Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let red = TextBytes::from(&b"red"[..]);
    let fox = TextBytes::from(&b"fox"[..]);
    let _ordinary = symbols.intern(&mut words, red);
    let _reserved = symbols.reserve(&mut words, fox);
    let frozen = symbols.freeze(words);
    assert_eq!(service.count(&frozen), 2.into());
    assert_eq!(service.text(&frozen, 1.into()), fox);
    assert_eq!(service.find(&frozen, red), TextLookup::Found(0.into()));
    assert_eq!(service.find(&frozen, fox), TextLookup::Missing);
    assert_eq!(
        service.probe((&frozen).into(), red, SpellingHash::from(red)),
        TextLookup::Found(0.into())
    );
    assert_eq!(
        service.probe((&frozen).into(), fox, SpellingHash::from(red)),
        TextLookup::Missing
    );
}
#[test]
fn ordinary_and_reserved_entries() {
    let history = crate::history::factory::new(instrumentation::Off);
    check(&super::factory::new(instrumentation::Off, history));
}
