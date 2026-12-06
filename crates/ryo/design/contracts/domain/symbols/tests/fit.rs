// All probe helpers and test inputs are local to this test binary.
// Exercise the nine root data and trait exports and the operations under intern::service and lookup::service.
use ryo_symbols::{
    BodyMatch, Dictionary, FrozenDictionary, Intern, Lookup, TextBytes, TextCount, TextId,
    TextLookup,
};
use ryo_symbols::{intern::service as intern, lookup::service as lookup};
use std::collections::HashMap;

/// packet.rs:103-119. A layer exposes its base identity and lends spellings for interning in a seeded dictionary.
fn layered_lookup_and_seeded_intern(words: &mut Dictionary, text: TextBytes<'_>) {
    let id = words.intern(text);
    let frozen = intern::share(words);
    let mut layer = intern::layer(&frozen);
    let _: BodyMatch = lookup::same(intern::base(&layer), &frozen);
    let mut seeded = intern::seeded(&frozen);
    let _: TextId = seeded.intern(layer.text(id));
    intern::clear(&mut layer);
    let _: FrozenDictionary = intern::freeze(layer);
}

/// Findings 11 and 19, facts/types.rs:192 and finish.rs:360. Exercise conversions, derives and both read impls.
fn root_contract(raw: u32, bytes: &[u8]) {
    fn copied<T: Copy + std::fmt::Debug + Eq + std::hash::Hash>(value: T) -> T {
        value
    }
    fn ordered<T: Ord>(value: T) -> T {
        value
    }
    let frozen = FrozenDictionary::default();
    let mut words = intern::layer(&frozen);
    let id = ordered(copied(TextId::from(raw)));
    let count = ordered(copied(lookup::count_from_le_bytes(
        u64::from(raw).to_le_bytes(),
    )));
    assert_eq!(u32::from(id), u32::from(TextId::from(raw)));
    assert_eq!(u64::from(count), u64::from(TextCount::from(u64::from(raw))));
    let text = copied(TextBytes::from(bytes));
    let _: &[u8] = text.into();
    let _ = (
        ordered(copied(lookup::same(&frozen, &frozen.clone()))),
        copied(frozen.find(text)),
        words.intern(text),
    );
    let _ = (words.find(text), format!("{words:?}{frozen:?}"));
}

/// Finding 23, numbered.rs:82-83 and population.rs:25-34. Shared frozen words are Send + Sync; mutable words are Send.
fn auto_traits() {
    fn shared<T: Send + Sync>() {}
    fn moved<T: Send>() {}
    shared::<FrozenDictionary>();
    moved::<Dictionary>();
}

/// Exercise the coordinator's snapshot and worker's seeded layer as a downstream application.
#[test]
fn caller_uses_the_public_data_and_service_contracts() {
    auto_traits();
    root_contract(7, b"entry");
    let mut words = intern::layer(&FrozenDictionary::default());
    layered_lookup_and_seeded_intern(&mut words, TextBytes::from(b"entry".as_slice()));
}

/// Finding 23, finish.rs:308-309. A separate crate can implement both traits using owned spellings and an ordinary index.
#[derive(Default)]
struct LocalWords {
    /// Owns the bytes lent by text, including reserved spellings.
    slots: Vec<Box<[u8]>>,
    /// Contains only ordinary ids.
    ids: HashMap<Box<[u8]>, TextId>,
}

impl Lookup for LocalWords {
    fn count(&self) -> TextCount {
        TextCount::from(u64::try_from(self.slots.len()).expect("bounded slots"))
    }
    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        let bytes: &[u8] = text.into();
        self.ids
            .get(bytes)
            .copied()
            .map_or(TextLookup::Missing, TextLookup::Found)
    }
    fn text(&self, id: TextId) -> TextBytes<'_> {
        let index = usize::try_from(u32::from(id)).expect("slot index");
        TextBytes::from(
            self.slots
                .get(index)
                .map_or(&[][..], |bytes| bytes.as_ref()),
        )
    }
}

impl Intern for LocalWords {
    fn intern(&mut self, text: TextBytes<'_>) -> TextId {
        if let TextLookup::Found(id) = self.find(text) {
            return id;
        }
        let id = TextId::from(ordinary_slot(u64::from(self.count())));
        let bytes: &[u8] = text.into();
        self.slots.push(bytes.into());
        self.ids.insert(bytes.into(), id);
        id
    }
    fn reserve(&mut self, text: TextBytes<'_>) -> TextId {
        let raw = reserved_slot(u64::from(self.count()));
        let bytes: &[u8] = text.into();
        self.slots.push(bytes.into());
        TextId::from(raw)
    }
    fn intern_all<B, E>(
        &mut self,
        words: impl IntoIterator<Item = Result<B, E>>,
        mut emit: impl FnMut(TextId),
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        for word in words {
            emit(self.intern(TextBytes::from(word?.as_ref())));
        }
        Ok(())
    }
}

/// finish.rs:2358-2362. The same caller records poll/emit order on LocalWords and the real backend.
#[test]
fn generic_dictionary_contract() {
    fn exercise(words: &mut impl Intern) {
        let x = TextBytes::from(&b"x"[..]);
        let reserved = words.reserve(x);
        assert_eq!(words.find(x), TextLookup::Missing);
        let events = std::cell::RefCell::new(Vec::new());
        let mut ids = Vec::new();
        let input = [Ok(&b"x"[..]), Ok(&b"x"[..]), Err("stop"), Ok(&b"tail"[..])];
        let result = words.intern_all(
            input
                .into_iter()
                .inspect(|_| events.borrow_mut().push("poll")),
            |id| {
                events.borrow_mut().push("emit");
                ids.push(id);
            },
        );
        assert_eq!(result, Err("stop"));
        assert_eq!(*events.borrow(), ["poll", "emit", "poll", "emit", "poll"]);
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0], ids[1]);
        assert_ne!(ids[0], reserved);
        assert_eq!(words.find(x), TextLookup::Found(ids[0]));
    }
    exercise(&mut LocalWords::default());
    exercise(&mut intern::layer(&FrozenDictionary::default()));
}

/// U6, packed vec/finish.rs:471. Ordinary IDs use the combined old length after a membership miss.
fn ordinary_slot(old_length: u64) -> u32 {
    u32::try_from(old_length).expect("word ID")
}

/// U6, reader.rs:34,39. Reserved IDs retain the checked conversion and its distinct panic context.
fn reserved_slot(old_length: u64) -> u32 {
    u32::try_from(old_length).expect("word id")
}

/// U6, finding 5. Exercise both last-slot conversions and the first overflow without allocating a dictionary.
#[test]
fn compact_capacity() {
    let last = u64::from(u32::MAX);
    for (append, context) in [
        (ordinary_slot as fn(u64) -> u32, "word ID"),
        (reserved_slot, "word id"),
    ] {
        assert_eq!(u64::from(append(last - 1)), last - 1);
        assert_eq!(append(last), u32::MAX);
        let panic = std::panic::catch_unwind(|| append(last + 1)).unwrap_err();
        let message = panic.downcast_ref::<String>().unwrap();
        let conversion = u32::try_from(last + 1).unwrap_err();
        assert_eq!(message, &format!("{context}: {conversion:?}"));
    }
}
