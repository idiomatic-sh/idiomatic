//! Worker-bound service implementing `Names` composite name building.
use super::interface::NamesServicePort;
use super::types::NameStart;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::concepts::symbol_table::types::{SymbolStorage, Symbols, SymbolsEngine};
use crate::author::types::{ByteSlice, Bytes};
use instrumentation::{Instruments, PointName};
use ryo_relations::cells::types::NamePlace;

use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, NameText, Offset};

/// Completes staged names with the caller's symbol policy.
#[derive(Clone)]
pub(super) struct NamesService<S, I> {
    /// Interns the completed suffix.
    table: S,
    /// Caller-selected worker recorder.
    instruments: I,
}
impl<S: SymbolTableServicePort, I: Instruments> NamesService<S, I> {
    /// Use the selected symbol table for composite names.
    pub(super) const fn new(table: S, instruments: I) -> Self {
        Self { table, instruments }
    }
}
impl<S: SymbolTableServicePort, I: Instruments> NamesServicePort for NamesService<S, I> {
    fn begin_name(&self, symbols: &Symbols) -> NameStart {
        let len = symbols.as_ref().derived.as_ref().len();
        NameStart(Count::from(len))
    }

    fn derived_of<'s>(&self, symbols: &'s Symbols) -> &'s Bytes {
        &symbols.as_ref().derived
    }

    fn end_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, from: NameStart) -> Symbol {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NamesService.end_name)
            )),
            || self.table.commit_name(symbols, source, from.0),
        )
    }
    fn name_count(&self, symbols: &Symbols) -> Count {
        Count::from(symbols.as_ref().start.len())
    }

    fn places_of<'s>(&self, symbols: &'s Symbols) -> &'s [NamePlace] {
        &symbols.as_ref().places
    }

    fn push_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, symbol: Symbol) {
        let engine = symbols.as_mut();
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
                let derived = engine.derived.as_mut();
                if start_index <= end_index && end_index <= derived.len() {
                    derived.extend_from_within(start_index..end_index);
                }
            }
            None => {}
        }
    }

    fn push_span(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Offset, end: Offset) {
        push_bytes(symbols.as_mut(), source, start, end);
    }

    fn push_text(&self, symbols: &mut Symbols, text: NameText<'_>) {
        symbols
            .as_mut()
            .derived
            .as_mut()
            .extend_from_slice(<&str>::from(text).as_bytes());
    }
}

/// Appends the source byte range `start..end` into `engine`'s derived byte buffer.
fn push_bytes(engine: &mut SymbolsEngine, source: ByteSlice<'_>, start: Offset, end: Offset) {
    let start_index = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
    let end_index = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
    let slice = <&[u8]>::from(source)
        .get(start_index..end_index)
        .unwrap_or(&[]);
    engine.derived.as_mut().extend_from_slice(slice);
}
