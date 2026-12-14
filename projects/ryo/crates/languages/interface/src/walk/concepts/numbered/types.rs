//! Storage types for `NumberedWalk`, its per-worker reader, and internal visit bridges.

use crate::author::concepts::symbol_table::interface::SymbolTable;
use crate::author::concepts::symbol_table::interface::TokenWordWorkers;
use crate::author::types::Bytes;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::interface::{WalkFactoryServicePort, WalkProviderServicePort};
use core::fmt;
use instrumentation::Instruments;
use ryo_relations::Symbol;
use ryo_symbols::{Dictionary, FrozenDictionary};

/// Wraps a worker factory and its checked vocabulary as a walk engine.
///
/// Conversion keeps the registration worker and freezes its fixed names before
/// calling the supplied function once to select the symbol table.
///
/// # Errors
///
/// [`NumberedWalk::try_from`] returns [`crate::FixedNamesError::Empty`] with the position
/// of an empty name or [`crate::FixedNamesError::Twice`] with the first and repeated
/// positions of a duplicate name.
pub struct NumberedWalk<W, I, D, S>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Factory selected by the provider for every reader.
    pub(super) workers: W,
    /// Registration instance used exclusively for metadata.
    pub(super) walk: W::Worker,
    /// Shared spelling policy supplied at registration.
    pub(super) table: S,
    /// Factory for per-worker dictionaries.
    pub(super) dictionaries: D,
    /// Grammar and fixed names validated once before the language was published.
    pub(super) vocabulary: WalkVocabulary,
    /// Frozen base dictionary containing `""` at slot 0 followed by checked fixed names.
    pub(super) base: FrozenDictionary,
    /// Measuring adapter injected at link time.
    pub(super) instruments: I,
}

/// Request a connection that can be placed in the ordinary language registry.
#[derive(Clone, Copy, Debug)]
pub struct OrdinaryRegistration<S>(
    /// Symbol policy selected by the caller for each registered language.
    pub S,
);

impl<W, I, D, S> fmt::Debug for NumberedWalk<W, I, D, S>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Per-worker reader opened from `NumberedWalk`, reusing scratch and per-file dictionaries.
pub struct TypedWalkReader<'a, W, I, D, S: SymbolTable>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Owning numbered walk sharing vocabulary, frozen base, and instruments.
    pub(super) walk: &'a NumberedWalk<W, I, D, S>,
    /// Per-reader parser or the reason this factory produced an incompatible worker.
    pub(super) worker: Result<W::Worker, WalkError>,
    /// Reusable language scratch allocated once per worker.
    pub(super) scratch: <W::Worker as WalkProviderServicePort>::Scratch,
    /// Spelling policy and recorder retained across all files on this worker.
    pub(super) tokens: <NumberedWalk<W, I, D, S> as TokenWordWorkers>::Collector<'a>,
    /// Reusable token-word buffer populated when `WordRequest::Wanted` is requested.
    pub(super) words: Vec<Symbol>,
    /// Per-file dictionary layer for catalog fills and concrete renders.
    pub(super) fact_words: Dictionary<I>,
    /// Independent per-file dictionary layer for named relations.
    pub(super) named_words: Dictionary<I>,
    /// Reusable per-file notes buffer cleared before each visit.
    pub(super) notes: Bytes,
}

impl<W, I, D, S: SymbolTable> fmt::Debug for TypedWalkReader<'_, W, I, D, S>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Callback supplied by the registry for one numbered visit.
pub(super) struct ClosureConsumer<'c, I, C: ?Sized>(
    pub &'c mut C,
    pub core::marker::PhantomData<fn() -> I>,
);
