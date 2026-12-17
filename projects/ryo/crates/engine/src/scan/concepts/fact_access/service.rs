//! Measure catalog requests and enforce the absence of language facts for unclaimed files.
use super::interface::FactAccessServicePort;
use super::types::NoFactReader;
use crate::scan::types::ScanPoint;
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;

use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, FileFactsServicePort, NamedFillServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::prepare::types::Demand;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_relations::catalog::types::Relation;

use ryo_symbols::intern::types::Dictionary;

use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::FileColumns;

/// The selected per-worker scan recorder.
#[derive(Clone)]
pub(super) struct FactAccessService<I> {
    instruments: I,
}

impl<I: Instruments> FactAccessService<I> {
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> FactAccessServicePort for FactAccessService<I> {
    type Kit = I;
    type File<'a, F>
        = MeasuredFileReader<'a, Self, F>
    where
        Self: 'a,
        F: FileFactsServicePort + 'a;
    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// Worker and the particular model it borrows for this visit.
pub(super) struct MeasuredFileReader<'a, A, F> {
    access: &'a A,
    source: &'a mut F,
}

impl<'a, A, F> MeasuredFileReader<'a, A, F> {
    /// Keep the provider inside the current worker visit.
    pub(super) fn with(access: &'a A, source: &'a mut F) -> Self {
        Self { access, source }
    }
}
impl<'a, A, F> From<(&'a A, &'a mut F)> for MeasuredFileReader<'a, A, F> {
    fn from((access, source): (&'a A, &'a mut F)) -> Self {
        Self::with(access, source)
    }
}

/// A catalog destination borrowed only for the selected fill.
pub(super) struct FactWriter<'a, F, T> {
    facts: &'a mut F,
    output: &'a mut T,
}
impl<'a, F, T> FactWriter<'a, F, T> {
    pub(super) fn with(facts: &'a mut F, output: &'a mut T) -> Self {
        Self { facts, output }
    }
}
impl<'a, F, T> From<(&'a mut F, &'a mut T)> for FactWriter<'a, F, T> {
    fn from((facts, output): (&'a mut F, &'a mut T)) -> Self {
        Self::with(facts, output)
    }
}
/// The buffer slice lives for the call, each table for its own enclosing frame.
pub(super) struct NamedFactWriter<'a, 'b, F, T> {
    facts: &'a mut F,
    output: &'a mut [&'b mut T],
}
impl<'a, 'b, F, T> NamedFactWriter<'a, 'b, F, T> {
    pub(super) fn with(facts: &'a mut F, output: &'a mut [&'b mut T]) -> Self {
        Self { facts, output }
    }
}
impl<'a, 'b, F, T> From<(&'a mut F, &'a mut [&'b mut T])> for NamedFactWriter<'a, 'b, F, T> {
    fn from((facts, output): (&'a mut F, &'a mut [&'b mut T])) -> Self {
        Self::with(facts, output)
    }
}
impl<A: FactAccessServicePort, F: FileFactsServicePort, T: TableFill> CatalogFillServicePort
    for FactWriter<'_, MeasuredFileReader<'_, A, F>, T>
{
    fn fill(self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let access = self.facts.access;
        let fill = F::Fill::from((&mut *self.facts.source, self.output));
        access
            .instruments()
            .measure(ScanPoint::FactFill.into(), || {
                fill.fill(relation, demand, words)
            })
    }
}

impl<A: FactAccessServicePort, F: FileFactsServicePort, T: TableFill> NamedFillServicePort
    for NamedFactWriter<'_, '_, MeasuredFileReader<'_, A, F>, T>
{
    fn named(self, request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        F::Named::from((&mut *self.facts.source, self.output)).named(request)
    }
}

impl<I: Instruments, F: FileFactsServicePort> FileFactsServicePort
    for MeasuredFileReader<'_, FactAccessService<I>, F>
{
    type Fill<'a, T>
        = FactWriter<'a, Self, T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = NamedFactWriter<'a, 'b, Self, T>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        self.source.completeness()
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        self.source.fills_are_complete()
    }
    fn notes(&mut self, tree: &FileColumns, bytes: ByteSlice<'_>, out: &mut Bytes) {
        self.source.notes(tree, bytes, out);
    }
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        self.source.render(request, words)
    }
}

// No writer is manufactured for an unclaimed file. The only way to enter
// these operations would be to borrow an inhabitant of the empty model.
impl<T: TableFill> From<(&mut NoFactReader, &mut T)> for NoFactReader {
    fn from((file, sink): (&mut Self, &mut T)) -> Self {
        match (sink, *file) {}
    }
}
impl<T: TableFill> From<(&mut NoFactReader, &mut [&mut T])> for NoFactReader {
    fn from((file, sinks): (&mut Self, &mut [&mut T])) -> Self {
        match (sinks, *file) {}
    }
}
impl CatalogFillServicePort for NoFactReader {
    fn fill(self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        match (relation, demand, words, self) {}
    }
}
impl NamedFillServicePort for NoFactReader {
    fn named(self, request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        match (request, self) {}
    }
}
impl FileFactsServicePort for NoFactReader {
    type Fill<'a, T>
        = Self
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = Self
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        match *self {}
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        match *self {}
    }
    fn notes(&mut self, tree: &FileColumns, bytes: ByteSlice<'_>, out: &mut Bytes) {
        match (tree, bytes, out, *self) {}
    }
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        match (request, words, *self) {}
    }
}
