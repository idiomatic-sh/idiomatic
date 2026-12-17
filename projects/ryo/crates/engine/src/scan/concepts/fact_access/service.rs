//! Scoped catalog measurements, lazy row rendering and the absence of a language model.
use super::interface::FactAccessServicePort;
use super::types::{NoFactReader, StepReader};
use crate::scan::constants::NO_NUMBERED_FILE_RENDER;
use crate::scan::types::ScanPoint;
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, FileFactsServicePort, NamedFillServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::errors::RenderRefusal;
use ryo_operators::prepare::types::Demand;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_relations::catalog::types::Relation;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;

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
pub(super) struct MeasuredFileReader<'a, A, F>(&'a A, &'a mut F);

impl<'a, A, F> MeasuredFileReader<'a, A, F> {
    /// Keep the provider inside the current worker visit.
    pub(super) fn with(access: &'a A, source: &'a mut F) -> Self {
        Self(access, source)
    }
}
impl<'a, A, F> From<(&'a A, &'a mut F)> for MeasuredFileReader<'a, A, F> {
    fn from((access, source): (&'a A, &'a mut F)) -> Self {
        Self::with(access, source)
    }
}

/// One catalog writer or one ordered batch of named writers.
pub(crate) struct FactWriter<'a, M, W>(&'a mut M, W);

impl<'a, M, W> FactWriter<'a, M, W> {
    /// Bind a writer before requesting any data.
    pub(super) fn with(model: &'a mut M, writer: W) -> Self {
        Self(model, writer)
    }
}
impl<'a, M, W> From<(&'a mut M, W)> for FactWriter<'a, M, W> {
    fn from((model, writer): (&'a mut M, W)) -> Self {
        Self::with(model, writer)
    }
}

impl<A: FactAccessServicePort, F: FileFactsServicePort, T: TableFill> CatalogFillServicePort
    for FactWriter<'_, MeasuredFileReader<'_, A, F>, &mut T>
{
    fn fill(self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let Self(MeasuredFileReader(access, source), writer) = self;
        let fill = F::Fill::from((&mut **source, writer));
        access
            .instruments()
            .measure(ScanPoint::FactFill.into(), || {
                fill.fill(relation, demand, words)
            })
    }
}

impl<A: FactAccessServicePort, F: FileFactsServicePort, T: TableFill> NamedFillServicePort
    for FactWriter<'_, MeasuredFileReader<'_, A, F>, &mut [&mut T]>
{
    fn named(self, request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let Self(MeasuredFileReader(_, source), writers) = self;
        F::Named::from((&mut **source, writers)).named(request)
    }
}

impl<A: FactAccessServicePort, F: FileFactsServicePort> FileFactsServicePort
    for MeasuredFileReader<'_, A, F>
{
    type Fill<'a, T>
        = FactWriter<'a, Self, &'a mut T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = FactWriter<'a, Self, &'a mut [&'b mut T]>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        self.1.completeness()
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        self.1.fills_are_complete()
    }
    fn notes(&mut self, tree: &FileColumns, bytes: ByteSlice<'_>, out: &mut Bytes) {
        self.1.notes(tree, bytes, out);
    }
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        self.1.render(request, words)
    }
}

impl<T: TableFill> CatalogFillServicePort for FactWriter<'_, NoFactReader, &mut T> {
    fn fill(self, _relation: Relation, _demand: &Demand, _words: &mut Dictionary) -> FactAnswer {
        FactAnswer::Refused(AbsenceCause::NoSuchConstruct)
    }
}

impl<T: TableFill> NamedFillServicePort for FactWriter<'_, NoFactReader, &mut [&mut T]> {
    fn named(self, _request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
}

impl FileFactsServicePort for NoFactReader {
    type Fill<'a, T>
        = FactWriter<'a, Self, &'a mut T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = FactWriter<'a, Self, &'a mut [&'b mut T]>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _tree: &FileColumns, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}

    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

impl<D: InternServicePort, F: FileFactsServicePort> RenderRows for StepReader<'_, '_, F, D> {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(move |request| {
            let (Some(facts_cell), Some(file_words_cell)) = (self.facts, self.file_words) else {
                return Err(OperatorFault::RenderRefused {
                    refusal: RenderRefusal::from(NO_NUMBERED_FILE_RENDER.to_owned()),
                });
            };
            let raw_outcome = {
                let mut facts = facts_cell.borrow_mut();
                let mut file_words = file_words_cell.borrow_mut();
                facts.render(request, &mut file_words)
            };
            let outcome = match raw_outcome {
                Ok(RenderOutcome::NotApplicable) => RenderOutcome::NotApplicable,
                Ok(RenderOutcome::Unsupported(reason)) => RenderOutcome::Unsupported(reason),
                Ok(RenderOutcome::Rendered(file_id)) => {
                    let run_id = {
                        let file_words = file_words_cell.borrow();
                        let spelling = TextBytes::from(&file_words[file_id]);
                        self.dictionaries.intern(self.run_words, spelling)
                    };
                    RenderOutcome::Rendered(run_id)
                }
                Err(walk_err) => {
                    return Err(OperatorFault::RenderRefused {
                        refusal: RenderRefusal::from(walk_err.to_string()),
                    });
                }
            };
            Ok(outcome)
        })
    }
}
