// Compile probes of domain/symbols: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ryo_symbols::{
    BodyMatch, Dictionary, FrozenDictionary, Intern, Lookup, TextBytes, TextCount, TextId, TextLookup,
};

/// Ledger L17 (review findings 3 and 4): `text` of an id at or above `count()` is called with no guard and answers a
/// text, as build 139's file words (mirrors `NameText(found.map_or_else(Default::default, |each| &*each.0))`
/// @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:257).
fn t<L: ryo_symbols::Lookup>(l: &L) -> usize {
    l.text(ryo_symbols::TextId(u32::MAX)).0.len()
}

/// Ledger L52 (consumed): the empty base a language makes a file's words over with no loaded programs (mirrors
/// `let words = file_words(&base_words(CheckedNames::default(), &[]));`
/// @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:149).
fn d() -> ryo_symbols::FrozenDictionary {
    ryo_symbols::FrozenDictionary::default()
}

/// Review finding 3: the screen's regex test reads the text of any Symbol cell of a file's words through `Lookup`, a
/// cell no table holds included, and tests it (mirrors `languages::facts::text(words, value).0.as_bytes()`
/// @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:165).
fn screen_cell_text<L: Lookup>(words: &L, cell: TextId, test: impl Fn(&[u8]) -> bool) -> bool {
    test(words.text(cell).0)
}

/// The word cache of perf row 39 (review coverage, `Dictionary::base` and `FrozenDictionary::same`): the translating
/// caller keeps the previous base by clone, asks `same` once per lent column, and interns each base and own text of
/// the file's words into the worker's run dictionary (mirrors
/// `if l::facts::base_changed(words, &mut run.fact_word_base) {`
/// @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:108). The two dictionaries are borrowed at once:
/// the file's words shared, the run's exclusively.
struct WordCache {
    previous: Vec<FrozenDictionary>,
    base_ids: Vec<TextId>,
}

fn translate(cache: &mut WordCache, words: &Dictionary, run: &mut Dictionary) -> Vec<TextId> {
    let base = words.base();
    let changed = match cache.previous.last() {
        Some(kept) => kept.same(base) == BodyMatch::Separate,
        None => true,
    };
    if changed {
        cache.previous.clear();
        cache.previous.push(base.clone());
        cache.base_ids = (0..base.count().0).map(|id| run.intern(words.text(TextId(id)))).collect();
    }
    let mut ids = cache.base_ids.clone();
    let TextCount(end) = words.count();
    ids.extend((base.count().0..end).map(|id| run.intern(words.text(TextId(id)))));
    ids
}

/// Review note 10: a caller that reads a text and then interns into the same dictionary copies the text first (one
/// scratch buffer reused), because `text` borrows the dictionary that `intern` changes (mirrors
/// `let text = String::from_utf8_lossy(self.text(symbol)).to_lowercase(); let lower = self.sym(text.as_bytes());`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:374-375).
fn lower_symbol(run: &mut Dictionary, scratch: &mut Vec<u8>, symbol: TextId) -> TextId {
    scratch.clear();
    scratch.extend(run.text(symbol).0.iter().map(u8::to_ascii_lowercase));
    run.intern(TextBytes(scratch))
}

/// M12: the coordinator shares its words, each closed worker is seeded from them on its own thread, and the absent
/// word is reserved (mirrors `let absent = u32::try_from(run.texts.len()).expect("word id"); run.texts.push(..);`
/// @2a207464c:crates/ryo/crates/executor/src/reader.rs:34-35 and `share_words` / `install`
/// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:15, :25).
fn closed_workers(coordinator: &mut Dictionary) -> Vec<TextCount> {
    let absent = coordinator.reserve(TextBytes(b""));
    let shared = coordinator.share();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let words = shared.clone();
                scope.spawn(move || {
                    let mut own = Dictionary::seeded(&words);
                    let found = own.find(TextBytes(b""));
                    let fresh = own.intern(TextBytes(b""));
                    debug_assert!(found != TextLookup::Found(absent) && fresh != absent);
                    own.count()
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

/// Review coverage 2 (REAL RUST): a file's words are made once per worker from the language's base and cleared per
/// file, on the worker's own thread; the frozen base is shared by reference across threads (mirrors
/// `pub fn clear_words(words: &mut FileWords) {` @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:154).
fn per_worker_layer(base: &FrozenDictionary, files: &[&[u8]]) -> TextCount {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut words = base.layer();
                for file in files {
                    words.clear();
                    words.intern(TextBytes(file));
                }
                words.count()
            })
            .join()
            .unwrap_or(TextCount(0))
    })
}

/// Review note 11: the four values print with `Debug` (build 139's `missing_debug_implementations`) and the two
/// borrowed answers are `Copy` (`missing_copy_implementations`) (mirrors `#[derive(Clone, Debug, Default)]` on
/// `pub struct BaseWords` @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:192).
fn printed(frozen: &FrozenDictionary, words: &Dictionary, text: TextBytes<'_>, found: TextLookup) -> String {
    let again = (text, found);
    format!("{frozen:?} {words:?} {text:?} {found:?} {again:?}")
}

/// Send and Sync of both values (spec 5.4): the frozen base crosses workers by clone and by shared reference; a
/// worker's dictionary moves to its thread.
fn auto_traits() {
    fn send_sync<T: Send + Sync>() {}
    fn send<T: Send>() {}
    send_sync::<FrozenDictionary>();
    send::<Dictionary>();
}

/// Neither trait is sealed (PATTERN.md rule 3): a second backend with a shared table behind a lock implements both in
/// safe Rust (mirrors `pub ids: FxHashMap<Rc<[u8]>, u32>,` @2a207464c:crates/ryo/crates/executor/src/finish.rs:301).
#[derive(Default)]
struct LockedWords {
    texts: Arc<Mutex<Vec<Box<[u8]>>>>,
    ids: HashMap<Box<[u8]>, TextId>,
    local: Vec<Box<[u8]>>,
}

impl Lookup for LockedWords {
    fn count(&self) -> TextCount {
        TextCount(u32::try_from(self.local.len()).unwrap_or(u32::MAX))
    }
    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        match self.ids.get(text.0) {
            Some(id) => TextLookup::Found(*id),
            None => TextLookup::Missing,
        }
    }
    fn text(&self, id: TextId) -> TextBytes<'_> {
        let at = usize::try_from(id.0).unwrap_or(usize::MAX);
        TextBytes(self.local.get(at).map_or(&[][..], |each| &each[..]))
    }
}

impl Intern for LockedWords {
    fn intern(&mut self, text: TextBytes<'_>) -> TextId {
        if let TextLookup::Found(id) = self.find(text) {
            return id;
        }
        let id = self.reserve(text);
        self.ids.insert(text.0.into(), id);
        id
    }
    fn reserve(&mut self, shown: TextBytes<'_>) -> TextId {
        let id = TextId(self.count().0);
        self.local.push(shown.0.into());
        if let Ok(mut shared) = self.texts.lock() {
            shared.push(shown.0.into());
        }
        id
    }
}
