//! Compact IDs, wide counts and zero-copy byte conversions.

use super::service::count_from_le_bytes;
use super::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use crate::intern::{interface::Intern as _, service::clear};
use crate::lookup::interface::Lookup as _;
use crate::{Dictionaries as _, DictionaryFactory};

#[test]
fn text_count_round_trip() {
    assert_eq!(
        u64::from(count_from_le_bytes((1_u64 << 32_u32).to_le_bytes())),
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
    use crate::Dictionary;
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
    moved::<Dictionary<instrumentation::Off>>();
}

#[test]
fn last_representable_id_is_visible_after_refused_writes() {
    let max = u64::from(u32::MAX);
    // Model a prefix ending two IDs below capacity without allocating billions of spellings.
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    words.next = (max - 1).into();
    let last = b"last".as_slice().into();
    assert_eq!(words.reserve(b"".as_slice().into()), (u32::MAX - 1).into());
    assert_eq!(words.intern(last), u32::MAX.into());
    assert_eq!(words.intern(last), u32::MAX.into());
    assert_eq!(words.count(), (max + 1).into());
    let used = |dictionary: &crate::Dictionary<instrumentation::Off>| {
        let slots = dictionary.own.as_ref().expect("allocated suffix");
        (
            crate::lookup::service::boundary_count(&slots.boundaries).0,
            slots.bytes.0.len(),
        )
    };
    let storage = used(&words);
    let new = b"new".as_slice().into();
    let verify =
        |dictionary: &mut crate::Dictionary<instrumentation::Off>,
         operation: fn(&mut crate::Dictionary<instrumentation::Off>, TextBytes<'_>) -> TextId,
         message: &str| {
            let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                operation(dictionary, new)
            }));
            let panic = failed.unwrap_err();
            assert!(panic.downcast_ref::<String>().unwrap().starts_with(message));
            assert_eq!(used(dictionary), storage);
            assert_eq!(dictionary.find(new), TextLookup::Missing);
        };
    verify(&mut words, crate::Dictionary::intern, "word ID");
    verify(&mut words, crate::Dictionary::reserve, "word id");
    assert_eq!(words.text(u32::MAX.into()), last);
    assert_eq!(words.count(), (max + 1).into());
    clear(&mut words);
    assert_eq!(words.intern(last), 0.into());
    assert_eq!(words.text(0.into()), last);
    assert_eq!(words.find(last), TextLookup::Found(0.into()));
}

#[test]
fn compact_limits_include_the_last_id_byte_length_and_offset() {
    use super::types::OrdinaryIndex;
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for _ in 0_u16..254 {
        let _reserved = words.reserve(b"".as_slice().into());
    }
    let _padding = words.reserve(vec![0x80; 65_535].as_slice().into());
    let short = [0xff; 255];
    let last = words.intern(short.as_slice().into());
    assert_eq!(u32::from(last), 255);
    assert!(matches!(
        words.own.as_ref().expect("allocated suffix").ordinary,
        OrdinaryIndex::Compact(_)
    ));
    assert_eq!(words.find(short.as_slice().into()), TextLookup::Found(last));
    let _next = words.intern(b"next".as_slice().into());
    assert!(matches!(
        words.own.as_ref().expect("allocated suffix").ordinary,
        OrdinaryIndex::Wide(_)
    ));
    assert_eq!(words.find(short.as_slice().into()), TextLookup::Found(last));

    let mut single =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let long = [0xff; 256];
    let first = single.intern(long.as_slice().into());
    assert!(matches!(
        single.own.as_ref().expect("allocated suffix").ordinary,
        OrdinaryIndex::Wide(_)
    ));
    assert_eq!(
        single.find(long.as_slice().into()),
        TextLookup::Found(first)
    );
    clear(&mut single);
    assert!(matches!(
        single.own.as_ref().expect("allocated suffix").ordinary,
        OrdinaryIndex::Wide(_)
    ));
    assert_eq!(single.find(long.as_slice().into()), TextLookup::Missing);
}

#[test]
fn clearing_a_resumed_suffix_restarts_its_global_ids_at_the_base() {
    use crate::intern::service::{freeze, share};
    let mut seed = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let initial = seed.intern(b"seed".as_slice().into());
    let base = freeze(seed);
    let mut words = DictionaryFactory::new(instrumentation::Off).layer(&base);
    let previous = words.intern(b"previous".as_slice().into());
    drop(share(&words));
    let resumed = words.intern(b"resumed".as_slice().into());
    assert_ne!(previous, resumed);
    clear(&mut words);
    let replacement = b"replacement".as_slice().into();
    assert_eq!(words.intern(replacement), previous);
    assert_eq!(words.text(previous), replacement);
    assert_eq!(words.find(replacement), TextLookup::Found(previous));
    assert_eq!(<&[u8]>::from(words.text(initial)), b"seed");
    assert_eq!(
        words.find(b"resumed".as_slice().into()),
        TextLookup::Missing
    );
}

#[test]
fn published_suffix_is_released_when_its_last_owner_leaves() {
    use crate::intern::service::{freeze, share};
    use std::sync::Arc;
    for exit in ["drop", "clear", "resume", "freeze", "unwind"] {
        let mut words =
            DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
        let name = b"one".as_slice().into();
        let id = words.intern(name);
        let old = Arc::downgrade(words.own.as_ref().expect("owned suffix"));
        let view = share(&words);
        assert_eq!(view.text(id), name);
        assert!(format!("{words:?}").len() < 5000);
        match exit {
            "clear" => {
                clear(&mut words);
                drop(words);
            }
            "resume" => {
                let _next = words.intern(b"two".as_slice().into());
                drop(words);
            }
            "freeze" => {
                assert_eq!(
                    crate::lookup::service::same(&view, &freeze(words)),
                    super::types::BodyMatch::Shared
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
        assert_eq!(view.text(id), name);
        drop(view);
        assert!(old.upgrade().is_none(), "{exit} kept the suffix alive");
    }
}

#[test]
fn simultaneous_shares_publish_once_and_cleared_storage_accepts_a_new_view() {
    use super::{service::same, types::BodyMatch};
    use crate::intern::service::share;
    use std::sync::{Arc, Barrier};
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let old = b"old".as_slice().into();
    let id = words.intern(old);
    let storage = Arc::as_ptr(words.own.as_ref().expect("owned storage"));
    let readers = Barrier::new(4);
    std::thread::scope(|scope| {
        let views = [(); 4].map(|()| {
            scope.spawn(|| {
                let _arrival = readers.wait();
                share(&words)
            })
        });
        let snapshots = views.map(|view| view.join().unwrap());
        for view in &snapshots {
            assert_eq!(same(view, &snapshots[0]), BodyMatch::Shared);
            assert_eq!(view.text(id), old);
        }
    });
    clear(&mut words);
    assert_eq!(
        Arc::as_ptr(words.own.as_ref().expect("spelling buffers retained")),
        storage
    );
    let new = b"new".as_slice().into();
    assert_eq!(words.intern(new), id);
    let replacement = share(&words);
    assert_eq!(replacement.find(old), TextLookup::Missing);
    assert_eq!(replacement.text(id), new);
}
