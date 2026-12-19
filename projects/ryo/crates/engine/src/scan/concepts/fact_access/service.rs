//! Measure catalog requests and enforce the absence of language facts for unclaimed files.
use super::interface::FactAccessServicePort;
use core::convert::Infallible;
use core::marker::PhantomData;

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
    /// Recorder for this worker and its borrowed operations.
    instruments: I,
}

impl<I: Instruments> FactAccessService<I> {
    /// Bind the worker or destination for the current operation.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> FactAccessServicePort for FactAccessService<I> {
    type Instruments = I;
    type Empty<'a>
        = NoFactReader<'a, Self>
    where
        Self: 'a;
    type File<'a, F>
        = MeasuredFileReader<'a, Self, F>
    where
        Self: 'a,
        F: FileFactsServicePort + 'a;
    fn instruments(&self) -> &I {
        &self.instruments
    }
}

/// Worker and the particular model it borrows for this visit.
pub(super) struct MeasuredFileReader<'a, A: FactAccessServicePort, F> {
    /// Recorder lent by the worker for this file.
    recorder: &'a A::Instruments,
    /// Source for the requested row projection.
    source: &'a mut F,
}

impl<'a, A: FactAccessServicePort, F> MeasuredFileReader<'a, A, F> {
    /// Keep the provider inside the current worker visit.
    pub(super) fn new<I>(recorder: &'a I, source: &'a mut F) -> Self
    where
        I: Instruments,
        A: FactAccessServicePort<Instruments = I>,
    {
        Self { recorder, source }
    }
}
impl<'a, A: FactAccessServicePort, F> From<(&'a A, &'a mut F)> for MeasuredFileReader<'a, A, F> {
    fn from((access, source): (&'a A, &'a mut F)) -> Self {
        Self::new(access.instruments(), source)
    }
}

/// A catalog destination borrowed only for the selected fill.
pub(super) struct FactWriter<'a, F, T> {
    /// File model selected by the language reader.
    facts: &'a mut F,
    /// Destination borrowed during the fill.
    output: &'a mut T,
}
impl<'a, F, T> FactWriter<'a, F, T> {
    /// Bind the worker or destination for the current operation.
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
    /// File model selected by the language reader.
    facts: &'a mut F,
    /// Destination borrowed during the fill.
    output: &'a mut [&'b mut T],
}
impl<'a, 'b, F, T> NamedFactWriter<'a, 'b, F, T> {
    /// Bind the worker or destination for the current operation.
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
        let recorder = self.facts.recorder;
        let fill = F::Fill::from((&mut *self.facts.source, self.output));
        recorder.measure(ScanPoint::FactFill.into(), || {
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

impl<A: FactAccessServicePort, F: FileFactsServicePort> FileFactsServicePort
    for MeasuredFileReader<'_, A, F>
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

/// No model can be lent by this worker if no language claimed the file.
pub(super) enum NoFactReader<'a, A, Absence = Infallible> {
    /// A borrowed worker could only obtain this evidence from an impossible file.
    Missing {
        /// The retained loan of the selected worker.
        worker: PhantomData<&'a A>,
        /// Proof that no file source exists in this configuration.
        absent: Absence,
    },
}

// There is no destination to bind without a source. The caller can only pass None.
impl<A, Absence: Copy, T: ?Sized> From<(&mut Self, &mut T)> for NoFactReader<'_, A, Absence> {
    fn from((source, _): (&mut Self, &mut T)) -> Self {
        let Self::Missing { worker, absent } = source;
        Self::Missing {
            worker: *worker,
            absent: *absent,
        }
    }
}
impl<A> CatalogFillServicePort for NoFactReader<'_, A> {
    fn fill(self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let (Self::Missing { absent, .. }, _, _, _) = (self, relation, demand, words);
        match absent {}
    }
}
impl<A> NamedFillServicePort for NoFactReader<'_, A> {
    fn named(self, request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let (Self::Missing { absent, .. }, _) = (self, request);
        match absent {}
    }
}
impl<I: Instruments> FileFactsServicePort for NoFactReader<'_, FactAccessService<I>> {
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
        let Self::Missing { absent, .. } = self;
        match *absent {}
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        let Self::Missing { absent, .. } = self;
        match *absent {}
    }
    fn notes(&mut self, tree: &FileColumns, bytes: ByteSlice<'_>, out: &mut Bytes) {
        let (Self::Missing { absent, .. }, _, _, _) = (self, tree, bytes, out);
        match *absent {}
    }
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        let (Self::Missing { absent, .. }, _, _) = (self, request, words);
        match *absent {}
    }
}
