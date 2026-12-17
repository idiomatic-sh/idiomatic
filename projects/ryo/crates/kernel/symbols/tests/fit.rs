#![cfg(test)]
//! Exercise the public symbols data, traits and service functions from an external crate.

use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{
    BodyMatch, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup,
};
use std::fmt::Debug;
use std::hash::Hash;
/// packet.rs:103-119. A layer exposes its base identity and lends spellings for interning in a seeded dictionary.
fn layered_lookup_and_seeded_intern(words: &mut Dictionary, text: TextBytes<'_>) {
    let symbols = {
        let history = ryo_symbols::history::factory::new(Off);
        let lookup = ryo_symbols::lookup::factory::new(Off, history);
        ryo_symbols::factory::new(Off, lookup)
    };
    let id = symbols.intern(words, text);
    let frozen = symbols.share(words);
    let mut layer = symbols.layer(&frozen);
    assert_eq!(
        BodyMatch::from((symbols.base(&layer), &frozen)),
        BodyMatch::Shared,
        "layer retains its base"
    );
    let mut seeded = symbols.seeded(&frozen);
    assert_eq!(
        symbols.intern(&mut seeded, symbols.text(&layer, id)),
        id,
        "seeded caller reuses the frozen ID"
    );
    symbols.clear(&mut layer);
    assert_eq!(
        symbols.count(&symbols.freeze(layer)),
        symbols.count(&frozen),
        "cleared layer retains its base"
    );
}

/// Findings 11 and 19, facts/types.rs:192 and finish.rs:360. Exercise conversions, derives and both read impls.
fn root_contract(raw: u32, bytes: &[u8]) {
    fn copied<T>(value: T) -> T
    where
        T: Copy + Debug + Eq + Hash,
    {
        value
    }
    fn ordered<T>(value: T) -> T
    where
        T: Ord,
    {
        value
    }
    let symbols = {
        let history = ryo_symbols::history::factory::new(Off);
        let lookup = ryo_symbols::lookup::factory::new(Off, history);
        ryo_symbols::factory::new(Off, lookup)
    };
    let frozen = FrozenDictionary::default();
    let mut words = symbols.layer(&frozen);
    let id = ordered(copied(TextId::from(raw)));
    let count = ordered(copied(TextCount::from(u64::from(raw).to_le_bytes())));
    assert_eq!(
        u32::from(id),
        raw,
        "ID round-trips through its raw representation"
    );
    assert_eq!(
        count,
        TextCount::from(u64::from(raw)),
        "little-endian count is lossless"
    );
    let text = copied(TextBytes::from(bytes));
    assert_eq!(
        <&[u8]>::from(text),
        bytes,
        "text conversion retains the bytes"
    );
    assert_eq!(
        ordered(copied(BodyMatch::from((&frozen, &frozen.clone())))),
        BodyMatch::Shared,
        "clone shares its snapshot"
    );
    assert_eq!(
        copied(symbols.find(&frozen, text)),
        TextLookup::Missing,
        "base is empty"
    );
    let assigned = symbols.intern(&mut words, text);
    assert_eq!(
        symbols.find(&words, text),
        TextLookup::Found(assigned),
        "caller can query its new ID"
    );
    assert!(
        !format!("{words:?}{frozen:?}").is_empty(),
        "both dictionaries expose Debug"
    );
}

/// Finding 23, numbered.rs:82-83 and population.rs:25-34. Shared frozen words are Send + Sync; mutable words are Send.
fn auto_traits() {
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

/// Exercise the coordinator's snapshot and worker's seeded layer as a downstream application.
#[test]
fn caller_uses_the_public_data_and_service_contracts() {
    let symbols = {
        let history = ryo_symbols::history::factory::new(Off);
        let lookup = ryo_symbols::lookup::factory::new(Off, history);
        ryo_symbols::factory::new(Off, lookup)
    };
    auto_traits();
    root_contract(7, b"entry");
    let mut words = symbols.layer(&FrozenDictionary::default());
    layered_lookup_and_seeded_intern(&mut words, TextBytes::from(b"entry".as_slice()));
}

/// U6, finish.rs:471. Ordinary insertion checks the current slot after a membership miss.
fn ordinary_slot(count: u64) -> u32 {
    u32::try_from(count).expect("word ID")
}

/// U6, reader.rs:34–39. Reserved insertion retains its distinct failure context.
fn reserved_slot(count: u64) -> u32 {
    u32::try_from(count).expect("word id")
}

/// U6, finding 5. Exercise both last-slot conversions and the first overflow without allocating a dictionary.
#[test]
fn compact_capacity() {
    fn check(append: fn(u64) -> u32, context: &str) {
        let last = u64::from(u32::MAX);
        assert_eq!(u64::from(append(last - 1)), last - 1);
        assert_eq!(u32::from(TextId::from(append(last))), u32::MAX);
        let panic = std::panic::catch_unwind(|| append(last + 1)).unwrap_err();
        let message = panic.downcast_ref::<String>().unwrap();
        let conversion = u32::try_from(last + 1).unwrap_err();
        assert_eq!(message, &format!("{context}: {conversion:?}"));
    }
    check(ordinary_slot, "word ID");
    check(reserved_slot, "word id");
}
