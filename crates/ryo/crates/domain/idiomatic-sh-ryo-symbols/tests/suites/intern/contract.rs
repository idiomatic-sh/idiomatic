//! A caller can supply either the production implementation or a private fake.

use crate::support::intern::fake::LocalWords;
use ryo_symbols::{FrozenDictionary, Intern, TextLookup, intern::service::layer};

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
    exercise(&mut layer(&FrozenDictionary::default()));
    exercise(&mut LocalWords::default());
}

/// Check every captured ID and the read-only hits against the real public ports.
#[test]
fn django_spellings_retain_recorded_ids() {
    use crate::support::intern::builder::restore;
    use ryo_symbols::Lookup as _;

    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/intern/django-words/case.toml");
    let capture = ryo_replay::Capture::load(&manifest).expect("valid captured Django spellings");
    let mut input = restore(&capture).expect("recorded starting dictionary");
    for (index, call) in input.calls.iter().enumerate() {
        let spelling = call.spelling.as_ref().into();
        if input.hits.contains(&index) {
            assert_eq!(input.words.find(spelling), TextLookup::Found(call.expected));
        }
        assert_eq!(input.words.intern(spelling), call.expected);
    }
}
