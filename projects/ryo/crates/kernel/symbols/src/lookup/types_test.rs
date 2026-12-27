//! Compact IDs, wide counts and zero-copy byte conversions.

use super::types::{BodyMatch, FrozenDictionary, OrdinaryIndex, TextBytes, TextId, TextLookup};
use crate::intern::interface::InternServicePort as _;
use crate::intern::types::{Dictionary, OwnedSuffix};
use crate::lookup::interface::LookupServicePort as _;
use crate::lookup::types::BoundaryCount;
use instrumentation::Off;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Barrier};

#[test]
fn text_count_round_trip() {
    assert_eq!(
        u64::from(crate::lookup::types::TextCount::from(
            (1_u64 << 32_u32).to_le_bytes()
        )),
        1_u64 << 32_u32
    );
}

#[test]
fn text_id_round_trip() {
    assert_eq!(u32::from(TextId::from(u32::MAX)), u32::MAX);
}

#[test]
fn text_bytes_round_trip() {
    let bytes = b"arbitrary\xff".as_slice();
    let back: &[u8] = TextBytes::from(bytes).into();
    assert!(core::ptr::eq(bytes, back));
}

#[test]
fn frozen_is_send_and_sync_dictionary_is_send() {
    fn shared<T>()
    where
        T: Send + Sync,
    {
    }
    fn moved<T>()
    where
        T: Send,
    {
    }
    shared::<FrozenDictionary>();
    moved::<Dictionary>();
}

#[test]
fn last_representable_id_is_visible_after_refused_writes() {
    let symbols = crate::intern::service_test::symbols(Off);
    let max = u64::from(u32::MAX);
    // Model a prefix ending two IDs below capacity without allocating billions of spellings.
    let mut words = symbols.layer(&FrozenDictionary::empty());
    words.next = (max - 1).into();
    let last = b"last".as_slice().into();
    assert_eq!(
        symbols.reserve(&mut words, b"".as_slice().into()),
        (u32::MAX - 1).into()
    );
    assert_eq!(symbols.intern(&mut words, last), u32::MAX.into());
    assert_eq!(symbols.intern(&mut words, last), u32::MAX.into());
    assert_eq!(symbols.count(&words), (max + 1).into());
    let used = |dictionary: &Dictionary| {
        let OwnedSuffix::Allocated(slots) = &dictionary.own else {
            panic!("allocated suffix");
        };
        (
            BoundaryCount::from(&slots.boundaries).0,
            slots.bytes.0.len(),
        )
    };
    let storage = used(&words);
    let new = b"new".as_slice().into();
    let verify = |dictionary: &mut Dictionary, reserve: bool, message: &str| {
        let failed = std::panic::catch_unwind(AssertUnwindSafe(|| {
            if reserve {
                symbols.reserve(dictionary, new)
            } else {
                symbols.intern(dictionary, new)
            }
        }));
        let panic = failed.unwrap_err();
        assert!(panic.downcast_ref::<String>().unwrap().starts_with(message));
        assert_eq!(used(dictionary), storage);
        assert_eq!(symbols.find(&*dictionary, new), TextLookup::Missing);
    };
    verify(&mut words, false, "word ID");
    verify(&mut words, true, "word id");
    assert_eq!(symbols.text(&words, u32::MAX.into()), last);
    assert_eq!(symbols.count(&words), (max + 1).into());
    symbols.clear(&mut words);
    assert_eq!(symbols.intern(&mut words, last), 0.into());
    assert_eq!(symbols.text(&words, 0.into()), last);
    assert_eq!(symbols.find(&words, last), TextLookup::Found(0.into()));
}

#[test]
fn compact_limits_include_the_last_id_byte_length_and_offset() {
    let symbols = crate::intern::service_test::symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::empty());
    for _ in 0_u16..254 {
        let _reserved = symbols.reserve(&mut words, b"".as_slice().into());
    }
    let _padding = symbols.reserve(&mut words, vec![0x80; 65_535].as_slice().into());
    let short = [0xff; 255];
    let last = symbols.intern(&mut words, short.as_slice().into());
    assert_eq!(u32::from(last), 255);
    assert!(matches!(
        &words.own,
        OwnedSuffix::Allocated(slots) if matches!(slots.ordinary, OrdinaryIndex::Compact(_))
    ));
    assert_eq!(
        symbols.find(&words, short.as_slice().into()),
        TextLookup::Found(last)
    );
    let _next = symbols.intern(&mut words, b"next".as_slice().into());
    assert!(matches!(
        &words.own,
        OwnedSuffix::Allocated(slots) if matches!(slots.ordinary, OrdinaryIndex::Wide(_))
    ));
    assert_eq!(
        symbols.find(&words, short.as_slice().into()),
        TextLookup::Found(last)
    );

    let mut single = symbols.layer(&FrozenDictionary::empty());
    let long = [0xff; 256];
    let first = symbols.intern(&mut single, long.as_slice().into());
    assert!(matches!(
        &single.own,
        OwnedSuffix::Allocated(slots) if matches!(slots.ordinary, OrdinaryIndex::Wide(_))
    ));
    assert_eq!(
        symbols.find(&single, long.as_slice().into()),
        TextLookup::Found(first)
    );
    symbols.clear(&mut single);
    assert!(matches!(
        &single.own,
        OwnedSuffix::Allocated(slots) if matches!(slots.ordinary, OrdinaryIndex::Wide(_))
    ));
    assert_eq!(
        symbols.find(&single, long.as_slice().into()),
        TextLookup::Missing
    );
}

#[test]
fn clearing_a_resumed_suffix_restarts_its_global_ids_at_the_base() {
    let symbols = crate::intern::service_test::symbols(Off);

    let mut seed = symbols.layer(&FrozenDictionary::empty());
    let initial = symbols.intern(&mut seed, b"seed".as_slice().into());
    let base = symbols.freeze(seed);
    let mut words = symbols.layer(&base);
    let previous = symbols.intern(&mut words, b"previous".as_slice().into());
    drop(symbols.share(&words));
    let resumed = symbols.intern(&mut words, b"resumed".as_slice().into());
    assert_ne!(previous, resumed);
    symbols.clear(&mut words);
    let replacement = b"replacement".as_slice().into();
    assert_eq!(symbols.intern(&mut words, replacement), previous);
    assert_eq!(symbols.text(&words, previous), replacement);
    assert_eq!(
        symbols.find(&words, replacement),
        TextLookup::Found(previous)
    );
    assert_eq!(<&[u8]>::from(symbols.text(&words, initial)), b"seed");
    assert_eq!(
        symbols.find(&words, b"resumed".as_slice().into()),
        TextLookup::Missing
    );
}

#[test]
fn published_suffix_is_released_when_its_last_owner_leaves() {
    let symbols = crate::intern::service_test::symbols(Off);
    for exit in ["drop", "clear", "resume", "freeze", "unwind"] {
        let mut words = symbols.layer(&FrozenDictionary::empty());
        let name = b"one".as_slice().into();
        let id = symbols.intern(&mut words, name);
        let OwnedSuffix::Allocated(own_slots) = &words.own else {
            panic!("owned suffix");
        };
        let old = Arc::downgrade(own_slots);
        let view = symbols.share(&words);
        assert_eq!(symbols.text(&view, id), name);
        assert!(format!("{words:?}").len() < 5000);
        match exit {
            "clear" => {
                symbols.clear(&mut words);
                drop(words);
            }
            "resume" => {
                let _next = symbols.intern(&mut words, b"two".as_slice().into());
                drop(words);
            }
            "freeze" => {
                assert_eq!(
                    BodyMatch::from((&view, &symbols.freeze(words))),
                    BodyMatch::Shared
                );
            }
            "unwind" => {
                let panic_payload = std::panic::catch_unwind(move || {
                    let _held = words;
                    panic!("cancel");
                })
                .expect_err("panic inside catch_unwind must propagate as Err");
                assert_eq!(
                    panic_payload.downcast_ref::<&str>().copied(),
                    Some("cancel")
                );
            }
            _ => drop(words),
        }
        assert!(old.upgrade().is_some());
        assert_eq!(symbols.text(&view, id), name);
        drop(view);
        assert!(old.upgrade().is_none(), "{exit} kept the suffix alive");
    }
}

#[test]
fn simultaneous_shares_publish_once_and_cleared_storage_accepts_a_new_view() {
    let symbols = crate::intern::service_test::symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::empty());
    let old = b"old".as_slice().into();
    let id = symbols.intern(&mut words, old);
    let OwnedSuffix::Allocated(own_storage) = &words.own else {
        panic!("owned storage");
    };
    let storage = Arc::as_ptr(own_storage);
    let readers = Barrier::new(4);
    std::thread::scope(|scope| {
        let views = [(); 4].map(|()| {
            scope.spawn(|| {
                let _arrival = readers.wait();
                symbols.share(&words)
            })
        });
        let snapshots = views.map(|view| view.join().unwrap());
        for view in &snapshots {
            assert_eq!(BodyMatch::from((view, &snapshots[0])), BodyMatch::Shared);
            assert_eq!(symbols.text(view, id), old);
        }
    });
    symbols.clear(&mut words);
    let OwnedSuffix::Allocated(retained_storage) = &words.own else {
        panic!("spelling buffers retained");
    };
    assert_eq!(Arc::as_ptr(retained_storage), storage);
    let new = b"new".as_slice().into();
    assert_eq!(symbols.intern(&mut words, new), id);
    let replacement = symbols.share(&words);
    assert_eq!(symbols.find(&replacement, old), TextLookup::Missing);
    assert_eq!(symbols.text(&replacement, id), new);
}

#[test]
fn borrowed_slot_projections_match_live_and_retained_storage() {
    let symbols = crate::intern::service_test::symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::empty());
    for slot in 0_u32..27 {
        let _id = symbols.intern(&mut words, slot.to_le_bytes().as_slice().into());
        drop(symbols.share(&words));
    }
    let frozen = symbols.share(&words);
    assert_eq!(super::types::TextCount::from(&words), 27.into());
    assert_eq!(super::types::TextCount::from(&frozen), 27.into());
    for slot in 0_u32..27 {
        let id = TextId::from(slot);
        assert_eq!(&words[id], &slot.to_le_bytes());
        assert!(core::ptr::eq(words[id].as_ptr(), frozen[id].as_ptr()));
    }
    assert_eq!(&words[TextId::from(27)], &[]);
    assert_eq!(&frozen[TextId::from(u32::MAX)], &[]);
}

#[test]
fn indexed_file_words_borrow_the_fixed_base_and_tolerate_missing_ids() {
    let symbols = crate::intern::service_test::symbols(Off);
    let mut base = symbols.layer(&FrozenDictionary::empty());
    let fixed = symbols.intern(&mut base, b"fixed".as_slice().into());
    let frozen = symbols.freeze(base);
    let mut file = symbols.layer(&frozen);
    let local = symbols.intern(&mut file, b"local".as_slice().into());
    assert_eq!(&file[fixed], b"fixed");
    assert!(std::ptr::eq(
        &raw const file[fixed],
        &raw const frozen[fixed]
    ));
    assert_eq!(&file[local], b"local");
    for missing in [TextId::from(2), TextId::from(u32::MAX)] {
        assert_eq!(&file[missing], &[]);
        assert_eq!(&frozen[missing], &[]);
        assert_eq!(<&[u8]>::from(symbols.text(&file, missing)), &file[missing]);
    }
    symbols.clear(&mut file);
    assert_eq!(&file[fixed], b"fixed");
    assert_eq!(&file[local], &[]);
}
