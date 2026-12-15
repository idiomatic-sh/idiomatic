//! Blanket [`FactAccess`] implementation for `ryo_language::FactSource` and [`NoFactSource`].

use super::interface::FactAccess;
use super::types::{NoFactSource, StepRenderer};
use crate::scan::constants::NO_NUMBERED_FILE_RENDER;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, FactAnswer, FactSource, FileCompleteness, FileRows,
    FillCompleteness, NamedRequest, SyntaxCompleteness, WalkError,
};
use ryo_operators::{
    Demand, OperatorFault, RenderOutcome, RenderRefusal, RenderRequest, RenderRows,
};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::{table::types::Count, table_fill::interface::TableFillServicePort as TableFill};
use ryo_tree::FileTree;

/// Calls `FactSource::named` with a slice of mutable filler references without naming `dyn TableFill`.
fn invoke_named_fill<F, W, I>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    fillers: &mut [W],
) -> Vec<Result<FileRows, WalkError>>
where
    F: FactSource<Instruments = I> + ?Sized,
    W: TableFill,
{
    fn with_sinks<S, R>(
        cap: Count,
        call: impl FnOnce(&mut [S]) -> R,
        build: impl FnOnce(&mut Vec<S>),
    ) -> R {
        let mut refs = Vec::with_capacity(usize::from(cap));
        build(&mut refs);
        call(&mut refs)
    }

    with_sinks(
        Count::from(fillers.len()),
        |refs| facts.named(request, refs),
        |refs| {
            for filler in fillers.iter_mut() {
                refs.push(filler);
            }
        },
    )
}

impl<F> FactAccess<F::Instruments> for F
where
    F: FactSource + ?Sized,
{
    fn completeness(&self) -> FileCompleteness {
        FactSource::completeness(self)
    }

    fn fill<W>(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary,
        out: &mut W,
    ) -> FactAnswer
    where
        W: TableFill,
    {
        FactSource::fill(self, relation, demand, words, out)
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        FactSource::fills_are_complete(self)
    }

    fn named<W>(
        &mut self,
        request: NamedRequest<'_, '_>,
        fillers: &mut [W],
    ) -> Vec<Result<FileRows, WalkError>>
    where
        W: TableFill,
    {
        invoke_named_fill(self, request, fillers)
    }

    fn notes(&mut self, tree: &FileTree<F::Instruments>, bytes: ByteSlice<'_>, out: &mut Bytes) {
        FactSource::notes(self, tree, bytes, out);
    }

    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        FactSource::render(self, request, words)
    }
}

impl<I> FactAccess<I> for NoFactSource
where
    I: instrumentation::Instruments,
{
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn fill<W>(
        &mut self,
        _relation: Relation,
        _demand: &Demand,
        _words: &mut Dictionary,
        _out: &mut W,
    ) -> FactAnswer
    where
        W: TableFill,
    {
        FactAnswer::Refused(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<W>(
        &mut self,
        _request: NamedRequest<'_, '_>,
        _fillers: &mut [W],
    ) -> Vec<Result<FileRows, WalkError>>
    where
        W: TableFill,
    {
        Vec::new()
    }

    fn notes(&mut self, _tree: &FileTree<I>, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}

    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

impl<D: ryo_symbols::intern::interface::InternServicePort, F: FactAccess<D::Instruments>> RenderRows
    for StepRenderer<'_, '_, F, D>
{
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
        mut each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        for request in requests {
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
                        let spelling =
                            ryo_symbols::lookup::types::TextBytes::from(&file_words[file_id]);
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
            each(outcome)?;
        }
        Ok(())
    }
}

/// A single file's fact source bound to the scan recorder for the duration of its lend.
pub(crate) struct BoundFacts<'a, F: ?Sized, I> {
    /// Typed source borrowed directly from the walk.
    source: &'a mut F,
    /// Recorder shared with file delivery.
    instruments: &'a I,
}

impl<'a, F: ?Sized, I> BoundFacts<'a, F, I> {
    /// Bind the source before any lazy or eager catalog reads.
    pub(crate) fn new(source: &'a mut F, instruments: &'a I) -> Self {
        Self {
            source,
            instruments,
        }
    }
}

impl<F, I> FactAccess<I> for BoundFacts<'_, F, I>
where
    F: FactAccess<I> + ?Sized,
    I: instrumentation::Instruments,
{
    fn completeness(&self) -> FileCompleteness {
        self.source.completeness()
    }

    fn fill<W>(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary,
        out: &mut W,
    ) -> FactAnswer
    where
        W: TableFill,
    {
        self.instruments
            .measure(crate::scan::types::ScanPoint::FactFill.into(), || {
                self.source.fill(relation, demand, words, out)
            })
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        self.source.fills_are_complete()
    }

    fn named<W>(
        &mut self,
        request: NamedRequest<'_, '_>,
        fillers: &mut [W],
    ) -> Vec<Result<FileRows, WalkError>>
    where
        W: TableFill,
    {
        self.source.named(request, fillers)
    }

    fn notes(&mut self, tree: &FileTree<I>, bytes: ByteSlice<'_>, out: &mut Bytes) {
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
