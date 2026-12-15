//! Storage types for `NumberedWalk`, its per-worker reader, and internal visit bridges.

use super::schema::NumberedWalk;
use crate::author::concepts::symbol_table::interface::SymbolTable;
use crate::author::concepts::symbol_table::interface::TokenWordWorkers;
use crate::author::types::Bytes;
use crate::connection::errors::WalkError;
use crate::walk::interface::{WalkFactoryServicePort, WalkProviderServicePort};
use core::fmt;
use instrumentation::Instruments;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;

/// Request a connection that can be placed in the ordinary language registry.
#[derive(Clone, Copy, Debug)]
pub struct OrdinaryRegistration<S, Trees>(
    /// Symbol policy selected by the caller for each registered language.
    pub S,
    /// Factory selected by the owner of the file buffers.
    pub Trees,
);

impl<W, I, D, S, Trees> fmt::Debug for NumberedWalk<W, I, D, S, Trees>
where
    Trees: ryo_tree::trees::interface::TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Per-worker reader opened from `NumberedWalk`, reusing scratch and per-file dictionaries.
pub struct TypedWalkReader<'a, W, I, D, S: SymbolTable, Trees>
where
    Trees: ryo_tree::trees::interface::TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Owning numbered walk sharing vocabulary, frozen base, and instruments.
    pub(super) walk: &'a NumberedWalk<W, I, D, S, Trees>,
    /// Reusable syntax columns, staging buffers and posting indexes.
    pub(super) tree: Trees::File,
    /// Per-reader parser or the reason this factory produced an incompatible worker.
    pub(super) worker: Result<W::Worker, WalkError>,
    /// Reusable language scratch allocated once per worker.
    pub(super) scratch: <W::Worker as WalkProviderServicePort>::Scratch,
    /// Spelling policy and recorder retained across all files on this worker.
    pub(super) tokens: <NumberedWalk<W, I, D, S, Trees> as TokenWordWorkers>::Collector<'a>,
    /// Reusable token-word buffer populated when `WordRequest::Wanted` is requested.
    pub(super) words: Vec<Symbol>,
    /// Per-file dictionary layer for catalog fills and concrete renders.
    pub(super) fact_words: Dictionary,
    /// Independent per-file dictionary layer for named relations.
    pub(super) named_words: Dictionary,
    /// Reusable per-file notes buffer cleared before each visit.
    pub(super) notes: Bytes,
}

impl<W, I, D, S: SymbolTable, Trees> fmt::Debug for TypedWalkReader<'_, W, I, D, S, Trees>
where
    Trees: ryo_tree::trees::interface::TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Callback supplied by the registry for one numbered visit.
pub(super) struct ClosureConsumer<'c, C: ?Sized>(pub &'c mut C);
