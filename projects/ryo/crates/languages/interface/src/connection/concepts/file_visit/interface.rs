//! Walked file handoff trait received by `WalkUseCase::walk`.

use super::types::FileFacts;
use crate::connection::concepts::fact_source::interface::FactSource;
use crate::connection::interface::Fillers;
use instrumentation::Instruments;

/// Fact sources bound to a single worker's walk and instrumentation.
pub trait FileSources<W: Fillers> {
    /// Exposes lazy facts over a borrowed parse.
    fn file_source<'a, 'f>(
        &'a self,
        file: &'a mut W::File<'f>,
    ) -> impl FactSource<Instruments = W::Instruments> + 'a
    where
        'f: 'a;

    /// Binds the consumer for this visit without transferring ownership of the parse.
    fn bind<'v>(
        &'v self,
        consumer: &'v mut impl FileVisit<Instruments = W::Instruments>,
    ) -> impl ParsedVisit<W> + 'v;
}

/// Receives a language's parsed file while its state lives.
pub trait ParsedVisit<W: Fillers + ?Sized> {
    /// Lends the provider state to the reader.
    fn visit(&mut self, parsed: super::types::ParsedFile<'_, '_, W>);
}

/// Consumes a walked file with a bound fact source.
pub trait FileVisit {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: Instruments;
    /// Consumes the walked file and its concrete `FactSource`.
    fn visit<F>(&mut self, file: FileFacts<'_, Self::Instruments, F>)
    where
        F: FactSource<Instruments = Self::Instruments>;
}
