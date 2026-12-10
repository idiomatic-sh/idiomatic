//! Unit test helpers for the `walk` use case.

use crate::fixtures::contract::ColumnSink;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource, FieldRequest,
    FileFacts, FileId, FileTree, FileVisit, FrozenDictionary, LanguageNaming, NoteRequest,
    Relation, RelationNeeds, SourcePath, WalkError, WalkRequest, layer, writer,
};

/// Result of running one walk and filling one relation.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of rows written into the first column.
    pub(crate) row_count: usize,
}

/// Builds a `Demand::Columns` requesting every column of a relation with `count` columns.
#[must_use = "builds a full-column demand for testing relation fills"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let cols: Vec<ColumnNumber> = (0..usize::from(count))
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// `FileVisit` callback capturing a single relation fill during unit tests.
struct CaptureFill {
    /// Relation to fill.
    relation: Relation,
    /// Demand passed to `FactSource::fill`.
    demand: Demand,
    /// Captured summary once visited.
    summary: Option<FillSummary>,
}

impl FileVisit for CaptureFill {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
    {
        let mut words = layer(&FrozenDictionary::default());
        let mut sink = ColumnSink::default();
        let answer = file
            .facts
            .fill(self.relation, &self.demand, &mut words, &mut sink);
        let row_count = sink.columns.first().map_or(0, Vec::len);
        self.summary = Some(FillSummary { answer, row_count });
    }
}

/// Walks `source` at `path` with `walk` and fills `relation` under `demand`.
///
/// # Errors
///
/// Propagates any `WalkError` returned by `walk.walk`.
pub(crate) fn fill_with<W>(
    walk: &W,
    path: SourcePath<'_>,
    source: SyntaxSource<'_>,
    relation: Relation,
    demand: Demand,
) -> Result<FillSummary, WalkError>
where
    W: WalkUseCase,
{
    let mut tree = FileTree::default();
    let mut builder = writer(&mut tree, W::KIND_COUNT);
    let mut scratch = W::Scratch::default();
    let needs = [relation];
    let mut capture = CaptureFill {
        relation,
        demand,
        summary: None,
    };
    walk.walk(
        WalkRequest {
            path,
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.0),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        RelationNeeds(&needs),
        &mut builder,
        &mut scratch,
        &mut capture,
    )?;
    Ok(capture.summary.unwrap_or(FillSummary {
        answer: FactAnswer::Refused(ryo_language::AbsenceCause::NotYetRead),
        row_count: 0,
    }))
}
