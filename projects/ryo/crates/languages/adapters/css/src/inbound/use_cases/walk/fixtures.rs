//! Unit test helpers for the `walk` use case.

use crate::fixtures::contract::ColumnSink;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource, FieldRequest,
    FileFacts, FileId, FileVisit, FrozenDictionary, Relation, SourcePath, WalkError, WalkRequest,
    writer,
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
    type Instruments = crate::fixtures::contract::QuietKit;
    fn visit<F>(&mut self, file: FileFacts<'_, crate::fixtures::contract::QuietKit, F>)
    where
        F: FactSource<Instruments = crate::fixtures::contract::QuietKit>,
    {
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
            &FrozenDictionary::default(),
        );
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
    W: WalkProviderServicePort<Instruments = crate::fixtures::contract::QuietKit>,
{
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut tree, W::KIND_COUNT);
    let mut scratch = W::Scratch::default();
    let mut capture = CaptureFill {
        relation,
        demand,
        summary: None,
    };
    ryo_language::walk::factory::new(
        walk,
        &mut builder,
        &mut scratch,
        &mut ryo_language::file_visit::factory::new(
            &crate::fixtures::contract::QuietKit,
            &mut capture,
        ),
    )
    .walk(WalkRequest {
        path,
        file: FileId::from(0_u32),
        source: ByteSlice::from(source.0),
        fields: FieldRequest::Wanted,
    })?;
    Ok(capture.summary.unwrap_or(FillSummary {
        answer: FactAnswer::Refused(ryo_language::AbsenceCause::NotYetRead),
        row_count: 0,
    }))
}
