//! Worker-bound service implementing per-file symbol interning and place lookup.
use super::interface::SymbolTableServicePort;
use super::types::NoteWord;
use super::types::{PlaceLookup, SymbolStorage, SymbolText, Symbols, SymbolsEngine};
use crate::author::types::ByteSlice;
#[cfg(test)]
use crate::author::types::Bytes;
use crate::author::types::ValidatedSource;
use crate::author::types::ValidationState;
use ryo_table::table::types::CellWord;

use hashbrown::HashTable;
use instrumentation::Instruments;
use rustc_hash::FxHasher;

use ryo_relations::cells::types::{
    FileId, Name, NamePlace, Origin, PlaceNumber, TextHash, WorkerNumber,
};
use ryo_relations::terms::interface::TermsServicePort;
use ryo_relations::terms::types::{Symbol, SymbolMeaning, UnknownReason};
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::hash::Hasher as _;

/// Per-worker table with the caller's closed vocabulary.
#[derive(Clone)]
pub(super) struct SymbolTableService<T, I> {
    /// Resolves closed terms.
    terms: T,
    /// Observes vocabulary work.
    instruments: I,
}
impl<T: TermsServicePort, I: Instruments> SymbolTableService<T, I> {
    /// Bind the worker’s term vocabulary and recorder.
    pub(super) const fn new(terms: T, instruments: I) -> Self {
        Self { terms, instruments }
    }
}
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

impl<T: TermsServicePort, I: Instruments> SymbolTableServicePort for SymbolTableService<T, I> {
    fn intern_source(
        &self,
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
        SymbolsMut(&mut symbols.0).find_or_add_hashed(
            source,
            text,
            hash,
            SymbolStorage::Source,
            ByteSpan { start, end },
        )
    }
    fn commit_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Count) -> Symbol {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SymbolTableService.commit_name)
            )
            .into(),
            || {
                let start_index = usize::from(start);
                let engine = &mut symbols.0;
                if start_index < usize::from(engine.committed) {
                    return Symbol::NO_SYMBOL;
                }
                let Some(bytes) = engine.derived.as_ref().get(start_index..) else {
                    return Symbol::NO_SYMBOL;
                };
                let text = ByteSlice::from(bytes);
                let hash = hash_of(text);
                let found = {
                    let known: &SymbolsEngine = engine;
                    known
                        .index
                        .find(u64::from(hash), |symbol| {
                            bytes_of(known, source, *symbol) == Ok(text)
                        })
                        .copied()
                };
                if let Some(existing) = found {
                    engine.derived.as_mut().truncate(start_index);
                    return existing;
                }
                let end_len = engine.derived.as_ref().len();
                let place = ByteSpan {
                    start: Offset::from(u32::try_from(start_index).unwrap_or(u32::MAX)),
                    end: Offset::from(u32::try_from(end_len).unwrap_or(u32::MAX)),
                };
                SymbolsMut(engine).insert_name(place, hash, SymbolStorage::Derived)
            },
        )
    }

    fn clear_symbols(&self, symbols: &mut Symbols) {
        SymbolsMut(&mut symbols.0).clear_and_shrink();
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SymbolTableService.intern_derived)
            )
            .into(),
            || SymbolsMut(&mut symbols.0).derive(source, text),
        )
    }

    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup {
        let number = u32::from(name.place);
        let cross = u32::from(PlaceNumber::CROSS_PLACE);
        if number & cross != 0_u32 {
            let at = usize::try_from(number & !cross).unwrap_or(usize::MAX);
            let engine = &across.0;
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
        match self.terms.symbol_meaning(symbol) {
            SymbolMeaning::Word(text) => SymbolText::Text(text),
            SymbolMeaning::Unassigned | SymbolMeaning::Unknown(_) => SymbolText::NoBytes,
            SymbolMeaning::Name => {
                let at = usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX);
                let engine = &symbols.0;
                let bytes = match engine.storage.get(at) {
                    Some(SymbolStorage::Source) => source,
                    Some(SymbolStorage::Derived) => ByteSlice::from(&engine.derived),
                    None => return SymbolText::NoBytes,
                };
                match (engine.start.get(at), engine.end.get(at)) {
                    (Some(&start), Some(&end)) => SymbolText::from((bytes, start, end)),
                    _ => SymbolText::NoBytes,
                }
            }
        }
    }

    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol {
        self.terms.unknown_symbol(reason)
    }

    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol {
        let engine = &mut symbols.0;
        let at = usize::from(u16::from(number));
        if let Some(known) = engine
            .vocabulary
            .get(at)
            .copied()
            .filter(|each| *each != Symbol::NO_SYMBOL)
        {
            return known;
        }
        let made = SymbolsMut(engine).derive(source, text);
        if engine.vocabulary.len() <= at {
            engine.vocabulary.resize(at + 1_usize, Symbol::NO_SYMBOL);
        }
        if let Some(slot) = engine.vocabulary.get_mut(at) {
            *slot = made;
        }
        made
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Why a symbol could not be resolved.
pub(crate) enum SymbolFailure {
    /// Handle outside this table.
    Unknown,
    /// Spelling outside its storage.
    InvalidRange,
    /// No symbol with this spelling.
    #[cfg(test)]
    Uninterned,
    #[cfg(test)]
    /// Only derived symbols cross files.
    NotDerived,
    #[cfg(test)]
    /// Place index exceeds its representation.
    PlaceCapacity,
}

/// Indexes `items` by a symbol's numeric handle.
#[cfg(test)]
#[must_use = "discarding the indexed item drops the symbol lookup"]
fn symbol_in<T>(items: &[T], symbol: Symbol) -> Result<&T, SymbolFailure> {
    items
        .get(usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX))
        .ok_or(SymbolFailure::Unknown)
}

/// Computes the hash of a borrowed byte spelling.
#[must_use = "discarding the hash drops the computed spelling digest"]
fn hash_of(text: ByteSlice<'_>) -> TextHash {
    let mut hasher = FxHasher::default();
    hasher.write(<&[u8]>::from(text));
    TextHash::from(hasher.finish())
}

/// Borrows the raw bytes of `symbol` from closed terms, source bytes, or derived storage.
#[must_use = "discarding the bytes drops the borrowed symbol spelling"]
fn bytes_of<'a>(
    engine: &'a SymbolsEngine,
    source: ByteSlice<'a>,
    symbol: Symbol,
) -> Result<ByteSlice<'a>, SymbolFailure> {
    let at = usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX);
    let start = usize::try_from(u32::from(
        *engine.start.get(at).ok_or(SymbolFailure::Unknown)?,
    ))
    .unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(
        *engine.end.get(at).ok_or(SymbolFailure::Unknown)?,
    ))
    .unwrap_or(usize::MAX);
    let holder = match engine.storage.get(at).ok_or(SymbolFailure::Unknown)? {
        SymbolStorage::Source => source,
        SymbolStorage::Derived => ByteSlice::from(&engine.derived),
    };
    <&[u8]>::from(holder)
        .get(start..end)
        .map(ByteSlice::from)
        .ok_or(SymbolFailure::InvalidRange)
}

/// Returns the stored hash of a file-local symbol.
#[cfg(test)]
#[must_use = "discarding the hash drops the symbol digest lookup"]
pub(crate) fn hash_of_symbol(
    engine: &SymbolsEngine,
    symbol: Symbol,
) -> Result<TextHash, SymbolFailure> {
    symbol_in(&engine.hash, symbol).copied()
}

/// Exports a derived symbol from a cross-file symbol pool as a `Name` marked with `CROSS_PLACE`.
#[cfg(test)]
#[must_use = "discarding the name drops the cross-file symbol reference"]
pub(super) fn name_made_across(symbols: &Symbols, symbol: Symbol) -> Result<Name, SymbolFailure> {
    let engine = &symbols.0;
    let Ok(at) = usize::try_from(u32::from(symbol)) else {
        return Err(SymbolFailure::Unknown);
    };
    if engine.storage.get(at) != Some(&SymbolStorage::Derived) {
        return Err(SymbolFailure::NotDerived);
    }
    Ok(Name {
        hash: hash_of_symbol(engine, symbol)?,
        place: PlaceNumber::from(u32::from(PlaceNumber::CROSS_PLACE) | u32::from(symbol)),
    })
}

/// Scoped mutable view over `SymbolsEngine` avoiding multiple inherent impls across modules.
struct SymbolsMut<'a>(&'a mut SymbolsEngine);

impl SymbolsMut<'_> {
    /// Clears all per-file symbol storage and shrinks oversized capacities back to retained limits.
    fn clear_and_shrink(&mut self) {
        let engine = &mut *self.0;
        engine.committed = Count::from(0_usize);
        engine.start.clear();
        if engine.start.capacity() > TRIGGER_SYMBOLS {
            engine.start.shrink_to(RETAIN_SYMBOLS);
        }
        engine.end.clear();
        if engine.end.capacity() > TRIGGER_SYMBOLS {
            engine.end.shrink_to(RETAIN_SYMBOLS);
        }
        engine.hash.clear();
        if engine.hash.capacity() > TRIGGER_SYMBOLS {
            engine.hash.shrink_to(RETAIN_SYMBOLS);
        }
        if engine.index.capacity() > TRIGGER_SYMBOLS {
            engine.index = HashTable::new();
        } else {
            engine.index.clear();
        }
        engine.storage.clear();
        if engine.storage.capacity() > TRIGGER_SYMBOLS {
            engine.storage.shrink_to(RETAIN_SYMBOLS);
        }
        engine.derived.0.clear();
        if engine.derived.0.capacity() > TRIGGER_DERIVED_BYTES {
            engine.derived.0.shrink_to(RETAIN_DERIVED_BYTES);
        }
        engine.vocabulary.clear();
        if engine.vocabulary.capacity() > TRIGGER_SPARSE_SYMBOLS {
            engine.vocabulary.shrink_to(RETAIN_SPARSE_SYMBOLS);
        }
        engine.places.clear();
        if engine.places.capacity() > TRIGGER_SYMBOLS {
            engine.places.shrink_to(RETAIN_SYMBOLS);
        }
        engine.notes.indexed.clear();
        if engine.notes.indexed.capacity() > TRIGGER_SPARSE_SYMBOLS {
            engine.notes.indexed.shrink_to(RETAIN_SPARSE_SYMBOLS);
        }
        engine.notes.listed.clear();
        if engine.notes.listed.capacity() > TRIGGER_SPARSE_SYMBOLS {
            engine.notes.listed.shrink_to(RETAIN_SPARSE_SYMBOLS);
        }
    }

    /// Looks up `text` by `hash` or inserts a new symbol using `place` and `storage`.
    fn find_or_add_hashed(
        &mut self,
        source: ByteSlice<'_>,
        text: ByteSlice<'_>,
        hash: TextHash,
        storage: SymbolStorage,
        place: ByteSpan,
    ) -> Symbol {
        let found = self
            .0
            .index
            .find(u64::from(hash), |symbol| {
                bytes_of(self.0, source, *symbol) == Ok(text)
            })
            .copied();
        if let Some(existing) = found {
            return existing;
        }
        self.insert_name(place, hash, storage)
    }

    /// Appends one symbol's span, hash, and storage owner together into this engine.
    fn insert_name(&mut self, place: ByteSpan, hash: TextHash, storage: SymbolStorage) -> Symbol {
        let engine = &mut *self.0;
        let symbol = Symbol::from(u32::try_from(engine.start.len()).unwrap_or(u32::MAX));
        if storage == SymbolStorage::Derived {
            engine.committed = Count::from(engine.derived.as_ref().len());
        }
        engine.storage.push(storage);
        engine.start.push(place.start);
        engine.end.push(place.end);
        engine.hash.push(hash);
        let hashes = &engine.hash;
        let inserted = engine.index.insert_unique(u64::from(hash), symbol, |each| {
            let slot = usize::try_from(u32::from(*each)).unwrap_or(usize::MAX);
            match hashes.get(slot) {
                Some(&stored) => u64::from(stored),
                None => 0_u64,
            }
        });
        debug_assert_eq!(
            *inserted.get(),
            symbol,
            "inserted symbol table entry must match symbol handle"
        );
        symbol
    }

    /// Interns a derived spelling into this engine's derived byte arena.
    fn derive(&mut self, source: ByteSlice<'_>, text: NameText<'_>) -> Symbol {
        let raw = <&str>::from(text).as_bytes();
        let slice = ByteSlice::from(raw);
        let hash = hash_of(slice);
        let found = self
            .0
            .index
            .find(u64::from(hash), |symbol| {
                bytes_of(self.0, source, *symbol) == Ok(slice)
            })
            .copied();
        if let Some(existing) = found {
            return existing;
        }
        let derived = self.0.derived.as_mut();
        let start = Offset::from(u32::try_from(derived.len()).unwrap_or(u32::MAX));
        derived.extend_from_slice(raw);
        let end = Offset::from(u32::try_from(derived.len()).unwrap_or(u32::MAX));
        self.insert_name(ByteSpan { start, end }, hash, SymbolStorage::Derived)
    }
}
/// Exports a per-file `symbol` as a `Name`, copying derived bytes into `arena` and logging its `NamePlace`.
#[cfg(test)]
#[must_use = "discarding the exported name drops the symbol reference"]
pub(crate) fn name_of(
    symbols: &Symbols,
    source: ByteSlice<'_>,
    symbol: Symbol,
    file: FileId,
    worker: WorkerNumber,
    arena: &mut Bytes,
    places: &mut Vec<NamePlace>,
) -> Result<Name, SymbolFailure> {
    let engine = &symbols.0;
    let bytes = bytes_of(engine, source, symbol)?;
    let hash = hash_of_symbol(engine, symbol)?;
    let Ok(number) = u32::try_from(places.len()) else {
        return Err(SymbolFailure::PlaceCapacity);
    };
    let place = PlaceNumber::from(number);
    let slot = usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX);
    if engine.storage.get(slot) == Some(&SymbolStorage::Source) {
        let start = *engine.start.get(slot).ok_or(SymbolFailure::Unknown)?;
        let end = *engine.end.get(slot).ok_or(SymbolFailure::Unknown)?;
        places.push(NamePlace {
            origin: Origin::Source,
            file,
            start,
            end,
        });
        return Ok(Name { hash, place });
    }
    let vec = arena.as_mut();
    let start = Offset::from(u32::try_from(vec.len()).unwrap_or(u32::MAX));
    vec.extend_from_slice(<&[u8]>::from(bytes));
    let end = Offset::from(u32::try_from(vec.len()).unwrap_or(u32::MAX));
    places.push(NamePlace {
        origin: Origin::Derived(worker),
        file,
        start,
        end,
    });
    Ok(Name { hash, place })
}

/// Probe the real lookup with a chosen fingerprint for collision tests.
#[cfg(test)]
pub(super) fn lookup_with_hash(
    engine: &SymbolsEngine,
    source: ByteSlice<'_>,
    text: ByteSlice<'_>,
    hash: TextHash,
) -> Result<Symbol, SymbolFailure> {
    engine
        .index
        .find(u64::from(hash), |symbol| {
            bytes_of(engine, source, *symbol) == Ok(text)
        })
        .copied()
        .ok_or(SymbolFailure::Uninterned)
}
/// Exercise source interning with a deliberately colliding fingerprint.
#[cfg(test)]
pub(super) fn insert_with_hash(
    engine: &mut SymbolsEngine,
    source: ByteSlice<'_>,
    text: ByteSlice<'_>,
    hash: TextHash,
    storage: SymbolStorage,
    place: ByteSpan,
) -> Symbol {
    SymbolsMut(engine).find_or_add_hashed(source, text, hash, storage, place)
}
/// Compute the same hash used to store a file's spelling for lookup probes.
#[cfg(test)]
pub(super) fn fingerprint(text: ByteSlice<'_>) -> TextHash {
    hash_of(text)
}
/// Read a collision chain member directly without decoding it.
#[cfg(test)]
pub(super) fn spelling<'a>(
    engine: &'a SymbolsEngine,
    source: ByteSlice<'a>,
    symbol: Symbol,
) -> Result<ByteSlice<'a>, SymbolFailure> {
    bytes_of(engine, source, symbol)
}

impl From<CellWord> for NoteWord {
    #[inline]
    fn from(word: CellWord) -> Self {
        Self(u64::from(word))
    }
}
/// Convert a validated source slice and span into `SymbolText` without recursive `From` dispatch.
fn validated_symbol_text<'a>(validated: &ValidatedSource<'a>, span: ByteSpan) -> SymbolText<'a> {
    SymbolText::from((validated, span))
}

impl<'a> From<(ByteSlice<'a>, Offset, Offset)> for SymbolText<'a> {
    fn from((source, start, end): (ByteSlice<'a>, Offset, Offset)) -> Self {
        if let ValidationState::Validated(validated) = source.1 {
            return validated_symbol_text(validated, ByteSpan { start, end });
        }
        let source: &[u8] = source.into();
        let (Ok(from), Ok(to)) = (
            usize::try_from(u32::from(start)),
            usize::try_from(u32::from(end)),
        ) else {
            return SymbolText::NoBytes;
        };
        match source.get(from..to).map(std::str::from_utf8) {
            Some(Ok(spelling)) => SymbolText::Text(spelling.into()),
            Some(Err(_)) => SymbolText::NotUtf8,
            None => SymbolText::NoBytes,
        }
    }
}
impl<'a> From<SymbolText<'a>> for NameText<'a> {
    fn from(source: SymbolText<'a>) -> Self {
        match source {
            SymbolText::Text(spelling) => spelling,
            SymbolText::NoBytes | SymbolText::NotUtf8 => "".into(),
        }
    }
}
