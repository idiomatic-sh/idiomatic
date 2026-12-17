//! Storage types for `NumberedWalk`, its per-worker reader, and internal visit bridges.
use super::schema::NumberedWalk;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::types::Bytes;
use crate::connection::errors::WalkError;
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::trees::interface::TreesServicePort;

/// Request a connection that can be placed in the ordinary language registry.
#[derive(Clone, Copy, Debug)]
pub struct OrdinaryRegistration<S, Trees>(
    /// Symbol policy selected by the caller for each registered language.
    pub S,
    /// Factory selected by the owner of the file buffers.
    pub Trees,
);

impl<W, I, D, S, Trees, E> Debug for NumberedWalk<W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Per-worker reader opened from `NumberedWalk`, reusing scratch and per-file dictionaries.
pub struct TypedWalkReader<'a, W, I, D, S: TokenWordsServicePort, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Owning numbered walk sharing vocabulary, frozen base, and instruments.
    pub(super) walk: &'a NumberedWalk<W, I, D, S, Trees, E>,
    /// Reusable syntax columns, staging buffers and posting indexes.
    pub(super) tree: Trees::File,
    /// Per-reader parser or the reason this factory produced an incompatible worker.
    pub(super) worker: Result<W::Worker, WalkError>,
    /// Reusable language scratch allocated once per worker.
    pub(super) scratch: <W::Worker as WalkProviderServicePort>::Scratch,
    /// Spelling policy and recorder retained across all files on this worker.
    pub(super) tokens: &'a S,
    /// Reusable token-word buffer populated when `WordRequest::Wanted` is requested.
    pub(super) words: Vec<Symbol>,
    /// Per-file dictionary layer for catalog fills and concrete renders.
    pub(super) fact_words: Dictionary,
    /// Independent per-file dictionary layer for named relations.
    pub(super) named_words: Dictionary,
    /// Reusable per-file notes buffer cleared before each visit.
    pub(super) notes: Bytes,
}

impl<W, I, D, S: TokenWordsServicePort, Trees, E> Debug
    for TypedWalkReader<'_, W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// The checked worker and its downstream consumer, borrowed together for the batch.
pub struct VisitSession<'a, R, C, const CLEAR: bool> {
    /// Reader owning the file buffers.
    pub(super) reader: &'a mut R,
    /// Consumer selected for the batch.
    pub(super) consumer: &'a mut C,
}

impl<'a, R, C, const CLEAR: bool> From<(&'a mut R, &'a mut C)> for VisitSession<'a, R, C, CLEAR> {
    fn from((reader, consumer): (&'a mut R, &'a mut C)) -> Self {
        Self { reader, consumer }
    }
}
