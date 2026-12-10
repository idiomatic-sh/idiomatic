//! Test fixtures for `walk` unit tests: demand builder and walk harness.

use crate::domain::file_view::types::MarkdownScratch;
use crate::domain::syntax::service::kinds;
use crate::fixtures::contract::{ColumnSink, EmptyProject};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FieldRequest, FileFacts, FileId,
    FileRelation, FileTree, FileVisit, Flag, FrozenDictionary, LanguageNaming, NamedRequest,
    NoteRequest, Relation, RelationNeeds, SourcePath, Symbols, WalkError, WalkRequest, layer,
    writer,
};

/// Summary of one filled catalog relation.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Fact answer returned by `fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns submitted to `TableFill`.
    pub(crate) columns: Count,
    /// Number of rows written in the first column.
    pub(crate) rows: Count,
}

/// Builds a `Demand::Columns` requesting every column `0..count`.
#[must_use = "constructs a full-column demand for unit tests"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let cols: Vec<ColumnNumber> = (0..usize::from(count))
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// Visitor capturing one relation fill during `WalkUseCase::walk`.
struct CaptureFill<'a> {
    /// Relation to request.
    relation: Relation,
    /// Column or existence demand.
    demand: &'a Demand,
    /// Captured summary once visited.
    summary: Option<FillSummary>,
}

impl FileVisit for CaptureFill<'_> {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: ryo_language::FactSource,
    {
        let mut words = layer(&FrozenDictionary::default());
        let mut sink = ColumnSink::default();
        let answer = file
            .facts
            .fill(self.relation, self.demand, &mut words, &mut sink);
        let rows = sink.columns.first().map_or(0, Vec::len);
        self.summary = Some(FillSummary {
            answer,
            columns: Count::from(sink.columns.len()),
            rows: Count::from(rows),
        });
    }
}

/// Walks `source` at `path` through `walk` and fills `relation` under `demand`.
///
/// # Errors
///
/// Propagates any `WalkError` returned by `walk.walk`.
pub(crate) fn fill_with<W>(
    walk: &W,
    path: SourcePath<'_>,
    source: SyntaxSource<'_>,
    relation: Relation,
    demand: &Demand,
) -> Result<FillSummary, WalkError>
where
    W: WalkUseCase<Scratch = MarkdownScratch>,
{
    let request = WalkRequest {
        path,
        file: FileId::from(0_u32),
        source: ByteSlice::from(source.0),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let mut scratch = MarkdownScratch::default();
    let mut file_tree = FileTree::default();
    let mut tree = writer(&mut file_tree, Count::from(kinds().count()));
    let mut visitor = CaptureFill {
        relation,
        demand,
        summary: None,
    };
    let needs = [relation];
    walk.walk(
        request,
        RelationNeeds(&needs),
        &mut tree,
        &mut scratch,
        &mut visitor,
    )?;
    visitor.summary.ok_or(WalkError::Unsupported)
}

/// Visitor probing `FactSource::named` with an unsupported named relation.
pub(crate) struct UnsupportedNamedVisitor<'a> {
    /// Original walk request.
    pub(crate) request: WalkRequest<'a>,
    /// Named relation to probe.
    pub(crate) unknown: FileRelation,
    /// Raised when `named` returns `Err(WalkError::Unsupported)`.
    pub(crate) unsupported: Flag,
}

impl FileVisit for UnsupportedNamedVisitor<'_> {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: ryo_language::FactSource,
    {
        let mut words = layer(&FrozenDictionary::default());
        let mut symbols = Symbols::default();
        let project = EmptyProject::default();
        let mut sink = ColumnSink::default();
        let relations = [&self.unknown];
        let named_req = NamedRequest {
            tree: file.tree,
            relations: &relations,
            request: self.request,
            project: &project,
            words: &mut words,
            symbols: &mut symbols,
        };
        let answers = file.facts.named(named_req, &mut [&mut sink]);
        if matches!(answers.as_slice(), [Err(WalkError::Unsupported)]) {
            self.unsupported = Flag::Raised;
        }
    }
}
