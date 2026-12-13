//! A caller can supply either the production implementation or a private fake.

use crate::support::intern::fake::LocalWords;
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_symbols::{FrozenDictionary, Intern, TextLookup};

/// Compare reserved slots and first occurrence guarantees through the public port.
fn exercise(words: &mut impl Intern) {
    let name = b"name".as_slice().into();
    let reserved = words.reserve(name);
    assert_eq!(
        words.find(name),
        TextLookup::Missing,
        "reserved slots are absent from the ordinary index"
    );
    let ordinary = words.intern(name);
    assert_ne!(reserved, ordinary, "reserve always creates a unique ID");
    assert_eq!(words.intern(name), ordinary, "ordinary IDs are stable");
    assert_eq!(
        words.text(reserved),
        words.text(ordinary),
        "both slots lend the same spelling"
    );
    let events = core::cell::RefCell::new(Vec::new());
    let input = [
        Ok(b"fresh".as_slice()),
        Ok(b"fresh".as_slice()),
        Err("stop"),
        Ok(b"tail".as_slice()),
    ];
    let mut emitted = Vec::new();
    let result = words.intern_all(
        input
            .into_iter()
            .inspect(|_| events.borrow_mut().push("poll")),
        |id| {
            events.borrow_mut().push("emit");
            emitted.push(id);
        },
    );
    assert_eq!(result, Err("stop"), "caller receives the first error");
    assert_eq!(
        *events.borrow(),
        ["poll", "emit", "poll", "emit", "poll"],
        "ordered prefix is emitted once"
    );
    assert_eq!(emitted.len(), 2, "error leaves the tail unpolled");
    assert_eq!(emitted.first(), emitted.last(), "duplicates keep their ID");
}

#[test]
fn generic_dictionary_contract() {
    exercise(&mut DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default()));
    exercise(&mut LocalWords::default());
}

/// Check every captured ID and the read-only hits against the real public ports.
#[test]
fn django_spellings_retain_recorded_ids() {
    use crate::support::intern::builder::{MANIFEST, restore};
    use ryo_symbols::Lookup as _;

    let capture = ryo_replay::Capture::load(std::path::Path::new(MANIFEST))
        .expect("valid captured Django spellings");
    let mut input = restore(&capture).expect("recorded starting dictionary");
    for (index, call) in input.calls.iter().enumerate() {
        let spelling = call.spelling.as_ref().into();
        if input.hits.contains(&index) {
            assert_eq!(input.words.find(spelling), TextLookup::Found(call.expected));
        }
        assert_eq!(input.words.intern(spelling), call.expected);
        assert_eq!(input.words.text(call.expected), spelling);
    }
}

/// Fork the real starting dictionary and derive pre-insert misses from the reference IDs.
#[test]
fn django_workers_preserve_snapshot_hits_and_misses() {
    use crate::support::intern::builder::{MANIFEST, restore};
    use ryo_symbols::Lookup as _;
    use ryo_symbols::intern::service::share;

    let capture =
        ryo_replay::Capture::load(std::path::Path::new(MANIFEST)).expect("pinned Django fixture");
    let input = restore(&capture).expect("captured starting dictionary");
    let seed = share(&input.words);
    let mut left = DictionaryFactory::new(instrumentation::Off).seeded(&seed);
    let mut right = DictionaryFactory::new(instrumentation::Off).layer(&seed);
    // RYS1 declares 306 base slots and 1,170 worker slots at entry.
    let mut next = 1_476_u32;
    assert_eq!(input.initial, u64::from(next));
    assert_eq!(u64::from(seed.count()), input.initial);
    let mut snapshots = vec![(next, seed)];
    for (index, batch) in input.calls.chunks(512).enumerate() {
        snapshots.extend([(next, share(&left)), (next, share(&right))]);
        let (first, second) = if index.is_multiple_of(2) {
            (&mut left, &mut right)
        } else {
            (&mut right, &mut left)
        };
        for call in batch {
            let spelling = call.spelling.as_ref().into();
            let id = u32::from(call.expected);
            let previous = if id == next {
                next += 1;
                TextLookup::Missing
            } else {
                assert!(id < next, "the captured IDs must be contiguous");
                TextLookup::Found(call.expected)
            };
            assert_eq!(first.find(spelling), previous);
            assert_eq!(first.intern(spelling), call.expected);
            assert_eq!(second.find(spelling), previous, "sibling writes stay local");
            assert_eq!(second.intern(spelling), call.expected);
            assert_eq!(first.text(call.expected), spelling);
            assert_eq!(second.text(call.expected), spelling);
        }
    }
    for (count, snapshot) in snapshots {
        for call in &input.calls {
            let spelling = call.spelling.as_ref().into();
            if u32::from(call.expected) < count {
                assert_eq!(snapshot.find(spelling), TextLookup::Found(call.expected));
                assert_eq!(snapshot.text(call.expected), spelling);
            } else {
                assert_eq!(snapshot.find(spelling), TextLookup::Missing);
            }
        }
    }
    assert_eq!(next - 1_476, 431, "derived first-insert misses per worker");
}

/// Existing immutable bytes stay at the same address across a worker fork.
#[test]
fn shared_spelling_bytes_survive_independent_workers() {
    use ryo_symbols::intern::service::{base, clear, freeze, share};
    use ryo_symbols::{Lookup, TextBytes, TextId};

    fn address(words: &impl Lookup, id: TextId) -> *const u8 {
        <&[u8]>::from(words.text(id)).as_ptr()
    }

    let common = TextBytes::from(b"common".as_slice());
    let reserved = TextBytes::from(b"reserved".as_slice());
    let mut initial =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let first = initial.intern(common);
    let absent = initial.reserve(reserved);
    let declared = freeze(initial);
    let mut left = DictionaryFactory::new(instrumentation::Off).seeded(&declared);
    assert_eq!(u64::from(base(&left).count()), 0);
    let own = left.intern(b"left".as_slice().into());
    let snapshot = share(&left);
    for id in [first, absent, own] {
        assert_eq!(address(&left, id), address(&snapshot, id));
    }
    assert_eq!(address(&declared, first), address(&snapshot, first));
    let mut right = DictionaryFactory::new(instrumentation::Off).seeded(&snapshot);
    let added = left.intern(b"left tail".as_slice().into());
    assert_eq!(
        right.find(b"left tail".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(right.intern(b"right tail".as_slice().into()), added);
    assert_eq!(left.text(added), b"left tail".as_slice().into());
    assert_eq!(right.text(added), b"right tail".as_slice().into());
    assert_eq!(snapshot.find(reserved), TextLookup::Missing);
    assert_eq!(snapshot.text(absent), reserved);
    clear(&mut left);
    assert_eq!(u64::from(left.count()), 0);
    assert_eq!(address(&snapshot, own), address(&right, own));

    let mut generation = freeze(right);
    for number in 0_u32..32 {
        let mut file = DictionaryFactory::new(instrumentation::Off).layer(&generation);
        let bytes = number.to_le_bytes();
        let slot = file.intern(bytes.as_slice().into());
        let original = address(&file, slot);
        generation = freeze(file);
        assert_eq!(
            generation.find(bytes.as_slice().into()),
            TextLookup::Found(slot)
        );
        assert_eq!(address(&generation, slot), original);
        assert_eq!(address(&generation, first), address(&declared, first));
        assert_eq!(generation.find(reserved), TextLookup::Missing);
    }
}
