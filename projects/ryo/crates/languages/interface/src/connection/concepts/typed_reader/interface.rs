//! Un-erased worker reader contract and its `NumberedConsumer` handle.

use super::types::NumberedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::concepts::fact_source::interface::FactSource;
use crate::connection::errors::WalkError;
use crate::connection::types::VisitRequest;
use ryo_tree::FileTree;

/// Typed consumer receiving a walked `NumberedFile` with a concrete `FactSource`.
pub trait NumberedConsumer {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Consumes one walked file and its concrete `FactSource`.
    fn consume<F>(&mut self, file: NumberedFile<'_, Self::Instruments, F>, symbols: &mut Symbols)
    where
        F: FactSource<Instruments = Self::Instruments>;
}

/// Un-erased worker reader opened from `NumberedWalk::open_typed`.
pub trait TypedReader {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Walks one file into `tree` and passes the numbered file to `consume`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Unsupported` when the language cannot read or parse the file.
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree<Self::Instruments>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer<Instruments = Self::Instruments>,
    ) -> Result<(), WalkError>;
}

/// A validated walk can open a statically dispatched reader or join the registry.
pub trait RegisteredWalk: Sized {
    /// Recorder shared by the worker and the linked pair.
    type Recorder: instrumentation::Instruments;
    /// Reader borrowing this worker.
    type Reader<'a>: TypedReader<Instruments = Self::Recorder>
    where
        Self: 'a;
    /// Transfer the checked walk and its project engine to the same registry entry.
    fn into_connection<P>(
        self,
        name: ryo_relations::LanguageName,
        build: crate::connection::concepts::vocabulary::types::LanguageBuild,
        project: P,
    ) -> crate::connection::concepts::language_connection::types::LanguageConnection<Self::Recorder>
    where
        P: crate::connection::concepts::manifest::interface::ProjectEngine + 'static;
    /// Retain static dispatch and reuse the checked vocabulary.
    fn open_typed(&self) -> Self::Reader<'_>;
}
