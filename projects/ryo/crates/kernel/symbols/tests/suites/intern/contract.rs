//! A caller can supply either the production implementation or a private fake.

use crate::support::intern::factory;
use crate::support::intern::factory::MANIFEST;
use crate::support::intern::fake::LocalWords;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_replay::Capture;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::TextIds;
use ryo_symbols::lookup::interface::LookupServicePort;
use ryo_symbols::lookup::types::{DictionaryView, FrozenDictionary, TextBytes, TextId, TextLookup};
use std::path::Path;
/// Compare reserved slots and first occurrence guarantees through the public port.
/// Check every captured ID and the read-only hits against the real public ports.
#[test]
fn django_spellings_retain_recorded_ids() {
    let symbols = factory::symbols(Off);

    let capture = Capture::load(Path::new(MANIFEST)).expect("valid captured Django spellings");
    let mut input = factory::restore(&capture).expect("recorded starting dictionary");
    for (index, call) in input.calls.iter().enumerate() {
        let spelling = call.spelling.as_ref().into();
        if input.hits.contains(&index) {
            assert_eq!(
                symbols.find(&input.words, spelling),
                TextLookup::Found(call.expected)
            );
        }
        assert_eq!(symbols.intern(&mut input.words, spelling), call.expected);
        assert_eq!(symbols.text(&input.words, call.expected), spelling);
    }
}

/// Fork the real starting dictionary and derive pre-insert misses from the reference IDs.
#[test]
fn django_workers_preserve_snapshot_hits_and_misses() {
    let symbols = factory::symbols(Off);

    let capture = Capture::load(Path::new(MANIFEST)).expect("pinned Django fixture");
    let input = factory::restore(&capture).expect("captured starting dictionary");
    let seed = symbols.share(&input.words);
    let mut left = symbols.seeded(&seed);
    let mut right = symbols.layer(&seed);
    // RYS1 declares 306 base slots and 1,170 worker slots at entry.
    let mut next = 1_476_u32;
    assert_eq!(input.initial, u64::from(next));
    assert_eq!(u64::from(symbols.count(&seed)), input.initial);
    let mut snapshots = vec![(next, seed)];
    for (index, batch) in input.calls.chunks(512).enumerate() {
        snapshots.extend([(next, symbols.share(&left)), (next, symbols.share(&right))]);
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
            assert_eq!(symbols.find(&*first, spelling), previous);
            assert_eq!(symbols.intern(first, spelling), call.expected);
            assert_eq!(
                symbols.find(&*second, spelling),
                previous,
                "sibling writes stay local"
            );
            assert_eq!(symbols.intern(second, spelling), call.expected);
            assert_eq!(symbols.text(&*first, call.expected), spelling);
            assert_eq!(symbols.text(&*second, call.expected), spelling);
        }
    }
    for (count, snapshot) in snapshots {
        for call in &input.calls {
            let spelling = call.spelling.as_ref().into();
            if u32::from(call.expected) < count {
                assert_eq!(
                    symbols.find(&snapshot, spelling),
                    TextLookup::Found(call.expected)
                );
                assert_eq!(symbols.text(&snapshot, call.expected), spelling);
            } else {
                assert_eq!(symbols.find(&snapshot, spelling), TextLookup::Missing);
            }
        }
    }
    assert_eq!(next - 1_476, 431, "derived first-insert misses per worker");
}

/// Existing immutable bytes stay at the same address across a worker fork.
#[test]
fn shared_spelling_bytes_survive_independent_workers() {
    fn address<'a>(
        symbols: &impl LookupServicePort,
        words: impl Into<DictionaryView<'a>>,
        id: TextId,
    ) -> *const u8 {
        <&[u8]>::from(symbols.text(words, id)).as_ptr()
    }
    let symbols = factory::symbols(Off);

    let common = TextBytes::from(b"common".as_slice());
    let reserved = TextBytes::from(b"reserved".as_slice());
    let mut initial = symbols.layer(&FrozenDictionary::empty());
    let first = symbols.intern(&mut initial, common);
    let absent = symbols.reserve(&mut initial, reserved);
    let declared = symbols.freeze(initial);
    let mut left = symbols.seeded(&declared);
    assert_eq!(u64::from(symbols.count(symbols.base(&left))), 0);
    let own = symbols.intern(&mut left, b"left".as_slice().into());
    let snapshot = symbols.share(&left);
    for id in [first, absent, own] {
        assert_eq!(
            address(&symbols, &left, id),
            address(&symbols, &snapshot, id)
        );
    }
    assert_eq!(
        address(&symbols, &declared, first),
        address(&symbols, &snapshot, first)
    );
    let mut right = symbols.seeded(&snapshot);
    let added = symbols.intern(&mut left, b"left tail".as_slice().into());
    assert_eq!(
        symbols.find(&right, b"left tail".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        symbols.intern(&mut right, b"right tail".as_slice().into()),
        added
    );
    assert_eq!(symbols.text(&left, added), b"left tail".as_slice().into());
    assert_eq!(symbols.text(&right, added), b"right tail".as_slice().into());
    assert_eq!(symbols.find(&snapshot, reserved), TextLookup::Missing);
    assert_eq!(symbols.text(&snapshot, absent), reserved);
    symbols.clear(&mut left);
    assert_eq!(u64::from(symbols.count(&left)), 0);
    assert_eq!(
        address(&symbols, &snapshot, own),
        address(&symbols, &right, own)
    );

    let mut generation = symbols.freeze(right);
    for number in 0_u32..32 {
        let mut file = symbols.layer(&generation);
        let bytes = number.to_le_bytes();
        let slot = symbols.intern(&mut file, bytes.as_slice().into());
        let original = address(&symbols, &file, slot);
        generation = symbols.freeze(file);
        assert_eq!(
            symbols.find(&generation, bytes.as_slice().into()),
            TextLookup::Found(slot)
        );
        assert_eq!(address(&symbols, &generation, slot), original);
        assert_eq!(
            address(&symbols, &generation, first),
            address(&symbols, &declared, first)
        );
        assert_eq!(symbols.find(&generation, reserved), TextLookup::Missing);
    }
}

/// Compare each mutation against a linear slot list, then stop on the first stream error.
fn exercise(service: &impl InternServicePort) {
    let mut model = LocalWords::default();
    let mut words = service.layer(&FrozenDictionary::empty());
    let value = TextBytes::from(&b"entry"[..]);
    for ordinary in [false, true, false, true] {
        let id = if ordinary {
            service.intern(&mut words, value)
        } else {
            service.reserve(&mut words, value)
        };
        assert_eq!(id, model.append(value, ordinary));
        assert_eq!(service.find(&words, value), model.find(value));
        assert_eq!(service.text(&words, id), value);
    }
    let input = [Ok(b"fresh"), Ok(b"fresh"), Err("stop"), Ok(b"later")];
    let mut ids = TextIds::empty();
    assert_eq!(
        service.intern_all(
            &mut ryo_symbols::intern::types::InternBatch {
                words: &mut words,
                ids: &mut ids,
            },
            input,
        ),
        Err("stop")
    );
    assert_eq!(ids.0.as_slice(), [TextId::from(3), TextId::from(3)]);
    assert_eq!(
        service.find(&words, b"later".as_slice().into()),
        TextLookup::Missing
    );
}

#[test]
fn generic_dictionary_contract() {
    exercise(&factory::symbols(Off));
    let recorder = Recorder::default();
    exercise(&factory::symbols(recorder.clone()));
    let record = recorder.snapshot().expect("all operations finished");
    let points = &record.threads[&std::thread::current().id()].points;
    assert_eq!(points["symbols.intern"].calls, 4);
    assert_eq!(points["symbols.find"].calls, 5);
}

#[test]
fn the_selected_history_and_lookup_observe_distinct_operations() {
    let history_events = Recorder::default();
    let lookup_events = Recorder::default();
    let history = ryo_symbols::history::factory::new(history_events.clone());
    let lookup = ryo_symbols::lookup::factory::new(lookup_events.clone(), history);
    let symbols = ryo_symbols::factory::new(Off, lookup);
    let mut first = symbols.layer(&FrozenDictionary::empty());
    let _seed = symbols.intern(&mut first, b"seed".as_slice().into());
    let mut second = symbols.layer(&symbols.freeze(first));
    let text = b"branch".as_slice().into();
    let id = symbols.intern(&mut second, text);
    let mut third = symbols.layer(&symbols.freeze(second));
    let _leaf = symbols.intern(&mut third, b"leaf".as_slice().into());
    let published = symbols.freeze(third);
    assert_eq!(symbols.find(&published, text), TextLookup::Found(id));
    let worker = std::thread::current().id();
    let history_report = history_events.snapshot().expect("publication finished");
    let lookup_report = lookup_events.snapshot().expect("lookup finished");
    let writes = &history_report.threads[&worker].points;
    let reads = &lookup_report.threads[&worker].points;
    assert_eq!(writes["symbols.history.publish"].calls, 1);
    assert_eq!(reads["symbols.find"].calls, 1);
    assert!(!writes.contains_key("symbols.find"));
    assert!(!reads.contains_key("symbols.history.publish"));
}
