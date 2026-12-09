//! Storage types for `NumberedWalk`, its per-worker reader, and internal visit bridges.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::Bytes;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::{RelationNeeds, WalkRequest};
use crate::walk::interface::WalkUseCase;
use core::fmt;
use instrumentation::{CountAmount, Instruments};
use ryo_relations::Symbol;
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::Count;

/// Wraps a `WalkUseCase` and measuring kit as the `WalkEngine` the engine drives.
pub struct NumberedWalk<W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    /// Underlying language walk implementation.
    walk: W,
    /// Static grammar field names captured once from `W::vocabulary()`.
    fields: FieldNames,
    /// Frozen base dictionary containing `""` at slot 0 followed by checked fixed names.
    base: FrozenDictionary,
    /// Measuring adapter injected at link time.
    instruments: I,
}

impl<W, I> fmt::Debug for NumberedWalk<W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Per-worker reader opened from `NumberedWalk`, reusing scratch and per-file dictionaries.
pub(super) struct TypedWalkReader<'a, W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    /// Owning numbered walk sharing vocabulary, frozen base, and instruments.
    pub walk: &'a NumberedWalk<W, I>,
    /// Reusable language scratch allocated once per worker.
    pub scratch: W::Scratch,
    /// Reusable token-word buffer populated when `Relation::SyntaxTree` is needed.
    pub words: Vec<Symbol>,
    /// Per-file dictionary layer for catalog fills and concrete renders.
    pub fact_words: Dictionary,
    /// Independent per-file dictionary layer for named relations.
    pub named_words: Dictionary,
    /// Reusable per-file notes buffer cleared before each visit.
    pub notes: Bytes,
}

/// Bridges `FileVisit::visit` from `WalkUseCase::walk` to `NumberedConsumer::consume`.
pub(super) struct Lend<'a, W, I, C>
where
    W: WalkUseCase,
    I: Instruments,
{
    /// Owning numbered walk carrying field names and instruments.
    pub walk: &'a NumberedWalk<W, I>,
    /// Per-file walk request.
    pub request: WalkRequest<'a>,
    /// Active relation needs for the visit.
    pub needs: RelationNeeds<'a>,
    /// Reusable token-word slice populated when `Relation::SyntaxTree` is requested.
    pub words: &'a mut Vec<Symbol>,
    /// Per-file dictionary for catalog fills and renders.
    pub fact_words: &'a mut Dictionary,
    /// Independent per-file dictionary for named relations.
    pub named_words: &'a mut Dictionary,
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
pub(super) struct ClosureConsumer<'c>(pub &'c mut dyn FnMut(NumberedFile<'_>, &mut Symbols));

/// Constructs a `NumberedWalk` from its validated parts.
pub(super) const fn make_numbered<W, I>(
    walk: W,
    fields: FieldNames,
    base: FrozenDictionary,
    instruments: I,
) -> NumberedWalk<W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    NumberedWalk {
        walk,
        fields,
        base,
        instruments,
    }
}

/// Borrows the underlying `WalkUseCase` from `numbered`.
pub(super) const fn walk_ref<W, I>(numbered: &NumberedWalk<W, I>) -> &W
where
    W: WalkUseCase,
    I: Instruments,
{
    &numbered.walk
}

/// Borrows the static field names from `numbered`.
pub(super) const fn fields_ref<W, I>(numbered: &NumberedWalk<W, I>) -> &FieldNames
where
    W: WalkUseCase,
    I: Instruments,
{
    &numbered.fields
}

/// Borrows the frozen base dictionary from `numbered`.
pub(super) const fn base_ref<W, I>(numbered: &NumberedWalk<W, I>) -> &FrozenDictionary
where
    W: WalkUseCase,
    I: Instruments,
{
    &numbered.base
}

/// Borrows the injected instruments kit from `numbered`.
pub(super) const fn instruments_ref<W, I>(numbered: &NumberedWalk<W, I>) -> &I
where
    W: WalkUseCase,
    I: Instruments,
{
    &numbered.instruments
}
