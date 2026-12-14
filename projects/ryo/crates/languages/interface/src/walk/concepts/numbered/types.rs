//! Storage types for `NumberedWalk`, its per-worker reader, and internal visit bridges.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::Bytes;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::{NoteRequest, WordRequest};
use crate::walk::interface::WalkUseCase;
use core::fmt;
use instrumentation::{CountAmount, Instruments};
use ryo_relations::Symbol;
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::Count;

/// Request a connection that can be placed in the ordinary language registry.
#[derive(Clone, Copy, Debug)]
pub struct OrdinaryRegistration;

/// Wraps a `WalkUseCase` and measuring kit as the `WalkEngine` the engine drives.
pub struct NumberedWalk<W, I, D>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
{
    /// Underlying language walk implementation.
    pub(super) walk: W,
    /// Factory for per-worker dictionaries.
    pub(super) dictionaries: D,
    /// Static grammar field names captured once from the supplied vocabulary.
    pub(super) fields: FieldNames,
    /// Frozen base dictionary containing `""` at slot 0 followed by checked fixed names.
    pub(super) base: FrozenDictionary,
    /// Measuring adapter injected at link time.
    pub(super) instruments: I,
}

impl<W, I, D> fmt::Debug for NumberedWalk<W, I, D>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Per-worker reader opened from `NumberedWalk`, reusing scratch and per-file dictionaries.
pub struct TypedWalkReader<'a, W, I, D>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
{
    /// Owning numbered walk sharing vocabulary, frozen base, and instruments.
    pub(super) walk: &'a NumberedWalk<W, I, D>,
    /// Reusable language scratch allocated once per worker.
    pub(super) scratch: W::Scratch,
    /// Reusable token-word buffer populated when `WordRequest::Wanted` is requested.
    pub(super) words: Vec<Symbol>,
    /// Per-file dictionary layer for catalog fills and concrete renders.
    pub(super) fact_words: Dictionary<I>,
    /// Independent per-file dictionary layer for named relations.
    pub(super) named_words: Dictionary<I>,
    /// Reusable per-file notes buffer cleared before each visit.
    pub(super) notes: Bytes,
}

impl<W, I, D> fmt::Debug for TypedWalkReader<'_, W, I, D>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Bridges `FileVisit::visit` from `WalkUseCase::walk` to `NumberedConsumer::consume`.
pub(super) struct Lend<'a, W, I, D, C>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
{
    /// Owning numbered walk carrying field names and instruments.
    pub walk: &'a NumberedWalk<W, I, D>,
    /// Whether per-file project notes are requested for this visit.
    pub notes_request: NoteRequest,
    /// Whether per-element token words are requested for this visit.
    pub words_request: WordRequest,
    /// Reusable token-word slice populated when `WordRequest::Wanted` is requested.
    pub words: &'a mut Vec<Symbol>,
    /// Per-file dictionary for catalog fills and renders.
    pub fact_words: &'a mut Dictionary<I>,
    /// Independent per-file dictionary for named relations.
    pub named_words: &'a mut Dictionary<I>,
    /// Reusable per-file notes buffer.
    pub notes: &'a mut Bytes,
    /// Per-file symbol arena lent by the caller.
    pub symbols: &'a mut Symbols,
    /// Downstream typed consumer receiving the numbered file.
    pub consume: &'a mut C,
    /// Element count recorded for `language.walk` measurement.
    pub elements: CountAmount,
    /// Number of times `FileVisit::visit` was invoked during this walk.
    pub visits: Count,
}

/// Adapts an erased `FnMut` callback into a `NumberedConsumer` for `NumberedReader::visit`.
// ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
pub(super) struct ClosureConsumer<'c, I>(pub &'c mut dyn FnMut(NumberedFile<'_, I>, &mut Symbols));
