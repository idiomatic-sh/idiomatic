//! Walked file handoff trait received by `WalkUseCase::walk`.

use super::types::FileFacts;
use crate::author::types::{ByteSlice, Bytes};
use crate::connection::errors::WalkError;
use crate::connection::interface::Fillers;
use crate::connection::types::{
    FactAnswer, FileCompleteness, FileRows, FillCompleteness, NamedRequest,
};
use instrumentation::Instruments;
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::Relation;
use ryo_symbols::Dictionary;
use ryo_table::TableFill;
use ryo_tree::FileTree;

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

/// Lent per-file view through which the engine fills relations, renders findings, and reads notes.
pub trait FactSource {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: Instruments;
    /// Reports syntax and lexical completeness of the walked file.
    fn completeness(&self) -> FileCompleteness;

    /// Fills one catalog relation column-by-column into `out`.
    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary<Self::Instruments>,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut dyn TableFill,
    ) -> FactAnswer;

    /// Reports whether file-wide fills are complete without eagerly building deferred semantic models.
    ///
    /// Per-relation partiality is reported lazily via `FactAnswer::Partial` when that relation is filled.
    fn fills_are_complete(&self) -> FillCompleteness;

    /// Writes each requested named relation into its matching sink.
    fn named(
        &mut self,
        request: NamedRequest<'_, '_, Self::Instruments>,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>>;

    /// Writes per-file notes into `out`.
    fn notes(&mut self, tree: &FileTree<Self::Instruments>, bytes: ByteSlice<'_>, out: &mut Bytes);

    /// Renders one requested node into `words`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError` if rendering fails due to a language error.
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary<Self::Instruments>,
    ) -> Result<RenderOutcome, WalkError>;
}
