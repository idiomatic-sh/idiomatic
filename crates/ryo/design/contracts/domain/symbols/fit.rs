// Compile consumers against the same nine root names that the built crate exports.
use ryo_symbols::{
    BodyMatch, Dictionary, FrozenDictionary, Intern, Lookup, TextBytes, TextCount, TextId,
    TextLookup,
};
use std::collections::HashMap;

/// Finding 20, facts/service.rs:257. This checks only the file-read signature. Tests exercise the empty fallback.
fn file_read_signature<L: Lookup>(words: &L) -> &[u8] {
    words.text(TextId::from(u32::MAX)).into()
}

/// Findings 3 and 17, facts/service.rs:58-77. Intern empty first, then fixed names, before sharing the vocabulary.
fn vocabulary(names: &[&[u8]]) -> FrozenDictionary {
    let mut words = FrozenDictionary::default().layer();
    words.intern(TextBytes::from(b"".as_slice()));
    for name in names {
        words.intern(TextBytes::from(*name));
    }
    words.freeze()
}

/// Finding 9, pair_checks.rs:159-165. Display matching can read a reserved id independently of ordinary membership.
fn screen_cell_text<L: Lookup>(words: &L, cell: TextId, test: impl Fn(&[u8]) -> bool) -> bool {
    test(words.text(cell).into())
}

/// Findings 4 and 21, reader_run/packet.rs:82-119. Keep base translations between files and own ids between binds.
#[derive(Default)]
struct WordCache {
    /// Identifies the base whose translations remain valid for this worker.
    previous: Option<FrozenDictionary>,
    /// Run ids in frozen-base order.
    base_ids: Vec<TextId>,
    /// Translated additions of the active file.
    own_ids: Vec<TextId>,
}

/// Finding 4, packet.rs:103-119. Keep a snapshot per qualifying slot; intern only unseen ordinary file ids.
fn translate<'a>(
    slot: &'a mut std::cell::OnceCell<Vec<TextId>>,
    cache: &mut WordCache,
    words: &Dictionary,
    run: &mut Dictionary,
    reserved: &HashMap<TextId, TextId>,
) -> &'a [TextId] {
    slot.get_or_init(|| {
        let base = words.base();
        let base_end = u32::from(base.count());
        let mut translated = |raw| {
            let id = TextId::from(raw);
            reserved
                .get(&id)
                .copied()
                .unwrap_or_else(|| run.intern(words.text(id)))
        };
        if cache
            .previous
            .as_ref()
            .is_none_or(|kept| kept.same(base) == BodyMatch::Separate)
        {
            cache.previous = Some(base.clone());
            cache.base_ids = (0..base_end).map(&mut translated).collect();
            cache.own_ids.clear();
        }
        let next = base_end + u32::try_from(cache.own_ids.len()).expect("file ids fit count");
        cache
            .own_ids
            .extend((next..u32::from(words.count())).map(translated));
        [cache.base_ids.as_slice(), &cache.own_ids].concat()
    })
}

/// Finding 21, packet.rs:82. Drop file slots and own-prefix translations together, retaining the worker's base ids.
fn next_file(cache: &mut WordCache, slots: &mut Vec<std::cell::OnceCell<Vec<TextId>>>) {
    slots.clear();
    cache.own_ids.clear();
}

/// Finding 22, finish.rs:374-375. Lower lossy UTF-8 with Unicode casing before interning into the same dictionary.
fn lower_symbol(run: &mut Dictionary, symbol: TextId) -> TextId {
    assert!(u32::from(symbol) < u32::from(run.count()));
    let lower = String::from_utf8_lossy(run.text(symbol).into()).to_lowercase();
    run.intern(TextBytes::from(lower.as_bytes()))
}

/// Findings 2 and 8, capture.rs:185-205. Check width and bounds and hold a stable subject across capture assignments.
fn capture(run: &mut Dictionary, raw: u64, null: u64, absent: TextId) -> Result<(), &'static str> {
    if raw == null {
        return Ok(());
    }
    let id = TextId::from(u32::try_from(raw).map_err(|_| "unbound capture text")?);
    if id == absent {
        return Ok(());
    }
    if u32::from(id) >= u32::from(run.count()) {
        return Err("unbound capture text");
    }
    let held = run.share();
    let Ok(subject) = std::str::from_utf8(held.text(id).into()) else {
        return Ok(());
    };
    run.intern_all(subject.split('/').map(|part| Ok(part.as_bytes())), |_| {})
}

/// Finding 8, finish.rs:2358-2362. Independent computed words are assigned in stream order into caller-owned output.
fn stream<B: AsRef<[u8]>, E>(
    dict: &mut Dictionary,
    words: impl IntoIterator<Item = Result<B, E>>,
    output: &mut Vec<TextId>,
) -> Result<(), E> {
    dict.intern_all(words, |id| output.push(id))?;
    Ok(())
}

/// Finding 5 and M1.48, population.rs:12-35. A closed worker seeds from a snapshot and keeps the absent ordinal.
fn closed_workers(coordinator: &mut Dictionary) -> TextId {
    let empty = TextBytes::from(b"".as_slice());
    let ordinary = coordinator.intern(empty);
    let absent = coordinator.reserve(empty);
    let shared = coordinator.share();
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut own = Dictionary::seeded(&shared);
                assert_eq!(own.intern(empty), ordinary);
                assert_ne!(ordinary, absent);
                assert_eq!(own.text(absent), empty);
                absent
            })
            .join()
            .expect("worker")
    })
}

/// Finding 17, numbered.rs:82-83,128-129. The worker lends and clears independent fact and named layers.
fn per_worker_layers(base: &FrozenDictionary, files: &[&[u8]]) {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut fact = base.layer();
                let mut named = base.layer();
                for &text in files {
                    fact.clear();
                    named.clear();
                    fact.intern(TextBytes::from(text));
                    named.intern(TextBytes::from(b"named".as_slice()));
                }
            })
            .join()
            .expect("reader")
    });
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
    let mut words = frozen.layer();
    let id = ordered(copied(TextId::from_le_bytes(raw.to_le_bytes())));
    let count = ordered(copied(TextCount::from_le_bytes(raw.to_le_bytes())));
    assert_eq!(u32::from(id), u32::from(TextId::from(raw)));
    assert_eq!(u32::from(count), u32::from(TextCount::from(raw)));
    let text = copied(TextBytes::from(bytes));
    let _: &[u8] = text.into();
    let _ = (
        ordered(copied(frozen.same(&frozen.clone()))),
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
        TextCount::from(u32::try_from(self.slots.len()).expect("bounded slots"))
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
        let id = self.reserve(text);
        let bytes: &[u8] = text.into();
        self.ids.insert(bytes.into(), id);
        id
    }
    fn reserve(&mut self, text: TextBytes<'_>) -> TextId {
        let raw = u32::from(self.count());
        assert!(raw < u32::MAX);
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
