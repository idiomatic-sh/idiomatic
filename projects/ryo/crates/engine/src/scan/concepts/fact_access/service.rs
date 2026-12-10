//! Blanket [`FactAccess`] implementation for `ryo_language::FactSource` and [`NoFactSource`].

use super::interface::FactAccess;
use super::types::NoFactSource;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, FactAnswer, FactSource, FileCompleteness, FileRows,
    FillCompleteness, NamedRequest, SyntaxCompleteness, WalkError,
};
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::Relation;
use ryo_symbols::Dictionary;
use ryo_table::{Count, TableFill};
use ryo_tree::FileTree;

/// Calls `FactSource::named` with a slice of mutable filler references without naming `dyn TableFill`.
fn invoke_named_fill<F, W>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    fillers: &mut [W],
) -> Vec<Result<FileRows, WalkError>>
where
    F: FactSource + ?Sized,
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

impl<F> FactAccess for F
where
    F: FactSource,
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

    fn fills_are_complete(&mut self) -> FillCompleteness {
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

    fn notes(&mut self, tree: &FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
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

impl FactAccess for NoFactSource {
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

    fn fills_are_complete(&mut self) -> FillCompleteness {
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

    fn notes(&mut self, _tree: &FileTree, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}

    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}
