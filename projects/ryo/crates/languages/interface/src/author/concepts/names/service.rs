//! Stateless service implementing `Names` composite name building.

use super::interface::Names;
use super::types::NameStart;
use crate::author::concepts::symbol_table::service::{bytes_of, hash_of, insert_name};
use crate::author::concepts::symbol_table::types::{SymbolStorage, Symbols, SymbolsEngine};
use crate::author::types::{ByteSlice, Bytes};
use ryo_relations::{cells::types::NamePlace, terms::types::Symbol};
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset};

impl NameStart {
    /// Wraps a derived buffer length as a `NameStart`.
    #[inline]
    pub(super) const fn from_count(offset: Count) -> Self {
        Self(offset)
    }

    /// Extracts the underlying byte offset as a `Count`.
    #[inline]
    pub(super) const fn as_count(self) -> Count {
        self.0
    }
}

/// Stateless unit service for `Names` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct NamesService;

/// Complete a composite name on the worker that requested its spelling.
#[derive(Debug)]
pub struct NameCompletionService<'i, I: instrumentation::Instruments> {
    /// Borrowed from the current writer.
    instruments: &'i I,
}

impl<'i, I: instrumentation::Instruments> NameCompletionService<'i, I> {
    /// Bind composite name completion to this worker.
    #[must_use = "use the bound service to complete the pending name"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Intern the pending text or reuse its existing symbol and release the duplicate bytes.
    #[must_use = "the symbol identifies the completed spelling"]
    pub fn end_name(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        from: NameStart,
    ) -> Symbol {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NameCompletionService.end_name)
            )),
            || NamesService.end_name(symbols, source, from),
        )
    }
}

impl Names for NamesService {
    fn begin_name(&self, symbols: &Symbols) -> NameStart {
        let len = <&[u8]>::from(symbols.engine().derived.as_slice()).len();
        NameStart::from_count(Count::from(len))
    }

    fn derived_of<'s>(&self, symbols: &'s Symbols) -> &'s Bytes {
        &symbols.engine().derived
    }

    fn end_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, from: NameStart) -> Symbol {
        let start_index = usize::from(from.as_count());
        let engine = symbols.engine_mut();
        let text = ByteSlice::from(
            <&[u8]>::from(engine.derived.as_slice())
                .get(start_index..)
                .unwrap_or_default(),
        );
        let hash = hash_of(text);
        let found = {
            let known: &SymbolsEngine = engine;
            known
                .index
                .find(u64::from(hash), |symbol| {
                    bytes_of(known, source, *symbol) == Some(text)
                })
                .copied()
        };
        if let Some(existing) = found {
            engine.derived.as_mut_vec().truncate(start_index);
            return existing;
        }
        let end_len = <&[u8]>::from(engine.derived.as_slice()).len();
        let place = ByteSpan {
            start: Offset::from(u32::try_from(start_index).unwrap_or(u32::MAX)),
            end: Offset::from(u32::try_from(end_len).unwrap_or(u32::MAX)),
        };
        insert_name(engine, place, hash, SymbolStorage::Derived)
    }

    fn name_count(&self, symbols: &Symbols) -> Count {
        Count::from(symbols.engine().start.len())
    }

    fn places_of<'s>(&self, symbols: &'s Symbols) -> &'s [NamePlace] {
        &symbols.engine().places
    }

    fn push_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, symbol: Symbol) {
        let engine = symbols.engine_mut();
        let at = usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX);
        let (Some(&start), Some(&end)) = (engine.start.get(at), engine.end.get(at)) else {
            return;
        };
        let storage = engine.storage.get(at).copied();
        match storage {
            Some(SymbolStorage::Source) => push_bytes(engine, source, start, end),
            Some(SymbolStorage::Derived) => {
                let start_index = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
                let end_index = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
                let derived = engine.derived.as_mut_vec();
                if start_index <= end_index && end_index <= derived.len() {
                    derived.extend_from_within(start_index..end_index);
                }
            }
            None => {}
        }
    }

    fn push_span(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Offset, end: Offset) {
        push_bytes(symbols.engine_mut(), source, start, end);
    }

    fn push_text(&self, symbols: &mut Symbols, text: NameText<'_>) {
        symbols
            .engine_mut()
            .derived
            .as_mut_vec()
            .extend_from_slice(<&str>::from(text).as_bytes());
    }
}

/// Appends the source byte range `start..end` into `engine`'s derived byte buffer.
fn push_bytes(engine: &mut SymbolsEngine, source: ByteSlice<'_>, start: Offset, end: Offset) {
    let start_index = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
    let end_index = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
    let slice = <&[u8]>::from(source)
        .get(start_index..end_index)
        .unwrap_or_default();
    engine.derived.as_mut_vec().extend_from_slice(slice);
}

/// Exports a per-file `symbol` as a `Name`, copying derived bytes into `arena` and logging its `NamePlace`.
#[cfg(test)]
#[must_use = "discarding the exported name drops the symbol reference"]
pub(crate) fn name_of(
    symbols: &Symbols,
    source: ByteSlice<'_>,
    symbol: Symbol,
    file: ryo_relations::cells::types::FileId,
    worker: ryo_relations::cells::types::WorkerNumber,
    arena: &mut Bytes,
    places: &mut Vec<NamePlace>,
) -> Option<ryo_relations::cells::types::Name> {
    use crate::author::concepts::symbol_table::service::hash_of_symbol;
    use ryo_relations::cells::types::{Name, Origin, PlaceNumber};

    let engine = symbols.engine();
    let bytes = bytes_of(engine, source, symbol)?;
    let hash = hash_of_symbol(engine, symbol)?;
    let Ok(number) = u32::try_from(places.len()) else {
        return None;
    };
    let place = PlaceNumber::from(number);
    let slot = usize::try_from(u32::from(symbol)).unwrap_or(usize::MAX);
    if engine.storage.get(slot) == Some(&SymbolStorage::Source) {
        let start = *engine.start.get(slot)?;
        let end = *engine.end.get(slot)?;
        places.push(NamePlace {
            origin: Origin::Source,
            file,
            start,
            end,
        });
        return Some(Name { hash, place });
    }
    let vec = arena.as_mut_vec();
    let start = Offset::from(u32::try_from(vec.len()).unwrap_or(u32::MAX));
    vec.extend_from_slice(<&[u8]>::from(bytes));
    let end = Offset::from(u32::try_from(vec.len()).unwrap_or(u32::MAX));
    places.push(NamePlace {
        origin: Origin::Derived(worker),
        file,
        start,
        end,
    });
    Some(Name { hash, place })
}
