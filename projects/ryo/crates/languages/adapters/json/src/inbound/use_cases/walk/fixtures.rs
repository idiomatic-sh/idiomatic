//! Test support for the JSON `walk` use case: column sink, full-column demand builder, and walk runner.

use crate::domain::file_view::types::JsonScratch;
use crate::fixtures::contract::ColumnSink;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource, FieldRequest,
    FileFacts, FileId, FileRelation, FileVisit, Flag, FrozenDictionary, NamedRequest, Relation,
    SourcePath, WalkError, WalkRequest, writer,
};

/// Summary of one `fill_with` invocation.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns pushed into the sink.
    pub(crate) columns: Count,
    /// Number of rows written in the first column.
    pub(crate) rows: Count,
}

/// Builds a full-column demand for `count` columns.
#[must_use = "constructs a full-column demand for unit tests"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let cols: Vec<ColumnNumber> = (0..usize::from(count))
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// Visitor that fills one relation inside `WalkUseCase::walk`.
struct SingleFillVisitor<'a> {
    /// Relation to fill.
    relation: Relation,
    /// Column demand.
    demand: &'a Demand,
    /// Captured summary after the fill.
    summary: Option<FillSummary>,
}

impl FileVisit for SingleFillVisitor<'_> {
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
            .fill(self.relation, self.demand, &mut words, &mut sink);
        let columns = Count::from(sink.columns.len());
        let rows = Count::from(sink.columns.first().map_or(0, Vec::len));
        self.summary = Some(FillSummary {
            answer,
            columns,
            rows,
        });
    }
}

/// Runs `walk` on `source` at `path` and fills `relation` under `demand`.
///
/// # Errors
///
/// Returns `WalkError` if `walk` refuses or fails on the input.
pub(crate) fn fill_with<W>(
    walk: &W,
    path: SourcePath<'_>,
    source: SyntaxSource<'_>,
    relation: Relation,
    demand: &Demand,
) -> Result<FillSummary, WalkError>
where
    W: WalkProviderServicePort<
            Instruments = crate::fixtures::contract::QuietKit,
            Scratch = JsonScratch,
        >,
{
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut tree, W::KIND_COUNT);
    let mut scratch = JsonScratch::default();
    let request = WalkRequest {
        path,
        file: FileId::from(0_u32),
        source: ByteSlice::from(source.0),
        fields: FieldRequest::Wanted,
    };
    let mut visitor = SingleFillVisitor {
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
            &mut visitor,
        ),
    )
    .walk(request)?;
    visitor.summary.ok_or(WalkError::Unsupported)
}

/// Visitor probing `FactSource::named` for an unsupported named relation.
pub(crate) struct UnsupportedNamedVisitor {
    /// Named relation to request.
    pub(crate) unknown: FileRelation,
    /// Raised when `FactSource::named` returns `[Err(WalkError::Unsupported)]`.
    pub(crate) unsupported: Flag,
}

impl FileVisit for UnsupportedNamedVisitor {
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
        let relations = [&self.unknown];
        let req = NamedRequest {
            relations: &relations,
            words: &mut words,
        };
        let answers = file.facts.named(req, &mut [&mut sink]);
        if matches!(answers.as_slice(), [Err(WalkError::Unsupported)]) {
            self.unsupported = Flag::Raised;
        }
    }
}

/// Records how many complete ordinal passes a visit performs.
#[derive(Clone, Debug, Default)]
pub(crate) struct OrdinalPasses(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl ryo_language::Instruments for OrdinalPasses {
    type Start = ryo_language::PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {
        if <&str>::from(start) == "ryo_json::domain::walked_values::service::FileViews.places" {
            let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    fn outcome(&self, _point: Self::Start, _outcome: ryo_language::OutcomeName) {}
}

impl FileVisit for OrdinalPasses {
    type Instruments = OrdinalPasses;
    fn visit<F>(&mut self, file: FileFacts<'_, OrdinalPasses, F>)
    where
        F: FactSource<Instruments = OrdinalPasses>,
    {
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(self.clone()),
            &FrozenDictionary::default(),
        );
        let before = self.0.load(std::sync::atomic::Ordering::Relaxed);
        for (relation, passes) in [
            (Relation::Comment, 0),
            (Relation::Entry, 1),
            (Relation::Mapping, 1),
            (Relation::SequenceElement, 1),
        ] {
            let mut sink = ColumnSink::default();
            let answer = file
                .facts
                .fill(relation, &Demand::Exists, &mut words, &mut sink);
            assert!(matches!(
                answer,
                FactAnswer::Answered(ryo_language::FillExtent::Asked)
            ));
            assert_eq!(
                self.0.load(std::sync::atomic::Ordering::Relaxed),
                before + passes
            );
        }
    }
}
