//! Stateless service implementing per-file symbol interning and place lookup.
use super::interface::{SymbolTable, TokenWordsServicePort};
use super::types::{PlaceLookup, SymbolStorage, SymbolText, Symbols, SymbolsEngine};
use crate::author::types::ByteSlice;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use hashbrown::HashTable;
use hashbrown::hash_table::OccupiedEntry;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use rustc_hash::FxHasher;
use ryo_relations::TermsService;
use ryo_relations::cells::types::{
    FileId, Name, NamePlace, Origin, PlaceNumber, TextHash, WorkerNumber,
};
use ryo_relations::terms::interface::TermsServicePort as _;
use ryo_relations::terms::types::{Symbol, SymbolMeaning};
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::hash::Hasher as _;

impl Symbols {
    /// Intern a project spelling in this cross-file pool. A manifest name has no
    /// backing source slice and shares storage with equal derived spellings.
    #[must_use = "the returned symbol identifies the spelling in this project"]
    pub fn intern_manifest(&mut self, text: NameText<'_>) -> Symbol {
        derive(self.engine_mut(), ByteSlice::from(&[][..]), text)
    }

    /// Borrows the internal engine for read access inside the crate.
    #[inline]
    pub(crate) fn engine(&self) -> &SymbolsEngine {
        self.as_ref()
    }

    /// Borrows the internal engine mutably inside the crate.
    #[inline]
    pub(crate) fn engine_mut(&mut self) -> &mut SymbolsEngine {
        self.as_mut()
    }

    /// Wraps a constructed engine inside `Symbols` for crate tests.
    #[cfg(test)]
    #[inline]
    pub(crate) fn from_engine(engine: SymbolsEngine) -> Self {
        Self::from(engine)
    }
}

/// Stateless unit service for `SymbolTable` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct SymbolTableService;

/// Symbol-table capacity above which vectors shrink back to `RETAIN_SYMBOLS` (hysteresis).
const TRIGGER_SYMBOLS: usize = 65_536;

/// Retained symbol-table capacity after shrinking an oversized table.
const RETAIN_SYMBOLS: usize = 4_096;

/// Derived-text byte capacity above which the buffer shrinks back to `RETAIN_DERIVED_BYTES` (`256 KiB`).
const TRIGGER_DERIVED_BYTES: usize = 256 * 1024;

/// Retained derived-text byte capacity after shrinking (`32 KiB`).
const RETAIN_DERIVED_BYTES: usize = 32 * 1024;

/// Sparse vocabulary/note vector capacity above which buffers shrink back to `RETAIN_SPARSE_SYMBOLS`.
const TRIGGER_SPARSE_SYMBOLS: usize = 4_096;

/// Retained sparse vocabulary/note capacity after shrinking.
const RETAIN_SPARSE_SYMBOLS: usize = 512;

/// Clears `vec` and shrinks it back to `retain` when its capacity exceeds `trigger`.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, trigger: Count, retain: Count) {
    vec.clear();
    if vec.capacity() > usize::from(trigger) {
        vec.shrink_to(usize::from(retain));
    }
}

impl SymbolTable for SymbolTableService {
    fn clear_symbols(&self, symbols: &mut Symbols) {
        let trigger_syms = Count::from(TRIGGER_SYMBOLS);
        let retain_syms = Count::from(RETAIN_SYMBOLS);
        let trigger_sparse = Count::from(TRIGGER_SPARSE_SYMBOLS);
        let retain_sparse = Count::from(RETAIN_SPARSE_SYMBOLS);
        let engine = symbols.engine_mut();
        clear_and_shrink_vec(&mut engine.start, trigger_syms, retain_syms);
        clear_and_shrink_vec(&mut engine.end, trigger_syms, retain_syms);
        clear_and_shrink_vec(&mut engine.hash, trigger_syms, retain_syms);
        if engine.index.capacity() > TRIGGER_SYMBOLS {
            engine.index = HashTable::new();
        } else {
            engine.index.clear();
        }
        clear_and_shrink_vec(&mut engine.storage, trigger_syms, retain_syms);
        clear_and_shrink_vec(
            engine.derived.as_mut_vec(),
            Count::from(TRIGGER_DERIVED_BYTES),
            Count::from(RETAIN_DERIVED_BYTES),
        );
        clear_and_shrink_vec(&mut engine.vocabulary, trigger_sparse, retain_sparse);
        clear_and_shrink_vec(&mut engine.places, trigger_syms, retain_syms);
        clear_and_shrink_vec(&mut engine.notes.indexed, trigger_sparse, retain_sparse);
        clear_and_shrink_vec(&mut engine.notes.listed, trigger_sparse, retain_sparse);
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol {
        derive(symbols.engine_mut(), source, text)
    }

    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup {
        let number = u32::from(name.place);
        let cross = u32::from(PlaceNumber::CROSS_PLACE);
        if number & cross != 0_u32 {
            let at = usize::try_from(number & !cross).unwrap_or(usize::MAX);
            let engine = across.engine();
            if engine.storage.get(at) != Some(&SymbolStorage::Derived) {
                return PlaceLookup::NoCrossFilePlace;
            }
            let (Some(&start), Some(&end)) = (engine.start.get(at), engine.end.get(at)) else {
                return PlaceLookup::NoCrossFilePlace;
            };
            return PlaceLookup::Found(NamePlace {
                origin: Origin::Derived(WorkerNumber::CROSS_FILE),
                file: FileId::NO_FILE,
                start,
                end,
            });
        }
        places
            .get(usize::try_from(number).unwrap_or(usize::MAX))
            .copied()
            .map_or(PlaceLookup::NoFilePlace, PlaceLookup::Found)
    }

    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        symbol: Symbol,
    ) -> SymbolText<'a> {
        let Some(bytes) = bytes_of(symbols.engine(), source, symbol) else {
            return SymbolText::NoBytes;
        };
        match std::str::from_utf8(<&[u8]>::from(bytes)) {
            Ok(text) => SymbolText::Text(NameText::from(text)),
            Err(_) => SymbolText::NotUtf8,
        }
    }

    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol {
        let engine = symbols.engine_mut();
        let at = usize::from(u16::from(number));
        if let Some(known) = engine
            .vocabulary
            .get(at)
            .copied()
            .filter(|each| *each != Symbol::NO_SYMBOL)
        {
            return known;
        }
        let made = derive(engine, source, text);
        if engine.vocabulary.len() <= at {
            engine.vocabulary.resize(at + 1_usize, Symbol::NO_SYMBOL);
        }
        if let Some(slot) = engine.vocabulary.get_mut(at) {
            *slot = made;
        }
        made
    }
}

/// Indexes `items` by a symbol's numeric handle.
#[must_use = "discarding the indexed item drops the symbol lookup"]
pub(crate) fn symbol_in<T>(items: &[T], symbol: Symbol) -> Option<&T> {
    items.get(usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX))
}

/// Computes the hash of a borrowed byte spelling.
#[must_use = "discarding the hash drops the computed spelling digest"]
pub(crate) fn hash_of(text: ByteSlice<'_>) -> TextHash {
    let mut hasher = FxHasher::default();
    hasher.write(<&[u8]>::from(text));
    TextHash::from(hasher.finish())
}

/// Borrows the raw bytes of `symbol` from closed terms, source bytes, or derived storage.
#[must_use = "discarding the bytes drops the borrowed symbol spelling"]
pub(crate) fn bytes_of<'a>(
    engine: &'a SymbolsEngine,
    source: ByteSlice<'a>,
    symbol: Symbol,
) -> Option<ByteSlice<'a>> {
    match TermsService.symbol_meaning(symbol) {
        SymbolMeaning::Word(text) => {
            return Some(ByteSlice::from(<&str>::from(text).as_bytes()));
        }
        SymbolMeaning::Unassigned | SymbolMeaning::Unknown(_) => return None,
        SymbolMeaning::Name => {}
    }
    let at = usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX);
    let start = usize::try_from(u32::from(*engine.start.get(at)?)).unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(*engine.end.get(at)?)).unwrap_or(usize::MAX);
    let holder = match engine.storage.get(at)? {
        SymbolStorage::Source => source,
        SymbolStorage::Derived => engine.derived.as_slice(),
    };
    <&[u8]>::from(holder).get(start..end).map(ByteSlice::from)
}

/// Returns the hash of `symbol`'s spelling, including closed-set terms.
#[cfg(test)]
#[must_use = "discarding the hash drops the symbol digest lookup"]
pub(crate) fn hash_of_symbol(engine: &SymbolsEngine, symbol: Symbol) -> Option<TextHash> {
    match TermsService.symbol_meaning(symbol) {
        SymbolMeaning::Word(text) => {
            return Some(hash_of(ByteSlice::from(<&str>::from(text).as_bytes())));
        }
        SymbolMeaning::Unassigned | SymbolMeaning::Unknown(_) => return None,
        SymbolMeaning::Name => {}
    }
    symbol_in(&engine.hash, symbol).copied()
}

/// Exports a derived symbol from a cross-file symbol pool as a `Name` marked with `CROSS_PLACE`.
#[cfg(test)]
#[must_use = "discarding the name drops the cross-file symbol reference"]
pub(crate) fn name_made_across(symbols: &Symbols, symbol: Symbol) -> Option<Name> {
    let engine = symbols.engine();
    let Ok(at) = usize::try_from(u32::from(symbol)) else {
        return None;
    };
    if engine.storage.get(at) != Some(&SymbolStorage::Derived) {
        return None;
    }
    Some(Name {
        hash: hash_of_symbol(engine, symbol)?,
        place: PlaceNumber::from(u32::from(PlaceNumber::CROSS_PLACE) | u32::from(symbol)),
    })
}

/// Looks up an already-interned symbol by precomputed hash and exact bytes.
#[must_use = "discarding the lookup drops any matching interned symbol"]
pub(crate) fn find_hashed_in(
    engine: &SymbolsEngine,
    source: ByteSlice<'_>,
    text: ByteSlice<'_>,
    hash: TextHash,
) -> Option<Symbol> {
    engine
        .index
        .find(u64::from(hash), |symbol| {
            bytes_of(engine, source, *symbol) == Some(text)
        })
        .copied()
}

/// Looks up `text` by `hash` or inserts a new symbol using `add`.
pub(crate) fn find_or_add_hashed(
    engine: &mut SymbolsEngine,
    source: ByteSlice<'_>,
    text: ByteSlice<'_>,
    hash: TextHash,
    storage: SymbolStorage,
    add: impl FnOnce(&mut SymbolsEngine) -> ByteSpan,
) -> Symbol {
    if let Some(found) = find_hashed_in(engine, source, text, hash) {
        return found;
    }
    let place = add(engine);
    insert_name(engine, place, hash, storage)
}

/// Appends one symbol's span, hash, and storage owner together into `engine`.
pub(crate) fn insert_name(
    engine: &mut SymbolsEngine,
    place: ByteSpan,
    hash: TextHash,
    storage: SymbolStorage,
) -> Symbol {
    let symbol = Symbol::from(u32::try_from(engine.start.len()).unwrap_or(u32::MAX));
    engine.storage.push(storage);
    engine.start.push(place.start);
    engine.end.push(place.end);
    engine.hash.push(hash);
    let hashes = &engine.hash;
    let _entry: OccupiedEntry<'_, Symbol> =
        engine.index.insert_unique(u64::from(hash), symbol, |each| {
            u64::from(symbol_in(hashes, *each).copied().unwrap_or_default())
        });
    symbol
}

/// Interns the source slice `start..end` without copying bytes, returning `NO_SYMBOL` if out of bounds.
pub(crate) fn intern(
    symbols: &mut Symbols,
    source: ByteSlice<'_>,
    start: Offset,
    end: Offset,
) -> Symbol {
    let start_index = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
    let end_index = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
    let Some(bytes) = <&[u8]>::from(source).get(start_index..end_index) else {
        return Symbol::NO_SYMBOL;
    };
    let text = ByteSlice::from(bytes);
    let hash = hash_of(text);
    find_or_add_hashed(
        symbols.engine_mut(),
        source,
        text,
        hash,
        SymbolStorage::Source,
        |_| ByteSpan { start, end },
    )
}

/// Interns a derived spelling into `engine`'s derived byte arena.
fn derive(engine: &mut SymbolsEngine, source: ByteSlice<'_>, text: NameText<'_>) -> Symbol {
    let raw = <&str>::from(text).as_bytes();
    let slice = ByteSlice::from(raw);
    let hash = hash_of(slice);
    find_or_add_hashed(
        engine,
        source,
        slice,
        hash,
        SymbolStorage::Derived,
        |pool| {
            let derived = pool.derived.as_mut_vec();
            let start = Offset::from(u32::try_from(derived.len()).unwrap_or(u32::MAX));
            derived.extend_from_slice(raw);
            let end = Offset::from(u32::try_from(derived.len()).unwrap_or(u32::MAX));
            ByteSpan { start, end }
        },
    )
}

/// Interns one ordered spelling batch using the worker's instrument selection.
pub(crate) struct TokenWordsService<'i, S, I> {
    /// Resolves spellings in this file's arena.
    table: &'i S,
    /// Borrowed walk worker kit, shared by this file's batch.
    instruments: &'i I,
}

impl<'i, S, I: Instruments> TokenWordsService<'i, S, I> {
    /// Bind this worker's policy and recorder for all of its visits.
    pub(super) const fn new(table: &'i S, instruments: &'i I) -> Self {
        Self { table, instruments }
    }
}

impl<'i, S, I: Instruments> From<(&'i S, &'i I)> for TokenWordsService<'i, S, I> {
    fn from((table, instruments): (&'i S, &'i I)) -> Self {
        Self::new(table, instruments)
    }
}

impl<S: SymbolTable, I: Instruments> TokenWordsServicePort for TokenWordsService<'_, S, I> {
    fn collect_words<'s, 'out>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = Option<NameText<'s>>>,
        words: &'out mut Vec<Symbol>,
    ) -> &'out [Symbol] {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::TokenWords));
        words.clear();
        words.reserve(spellings.len());
        for spelling in spellings {
            words.push(spelling.map_or(Symbol::NO_SYMBOL, |text| {
                self.table.intern_derived(symbols, source, text)
            }));
        }
        let value = CountAmount::from(u64::try_from(words.len()).unwrap_or(u64::MAX));
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Elements),
                value,
            }],
        );
        words
    }
}
