//! Test support for the per-file `walk` use case: helper visitor for exercising `WalkUseCase::walk`.

use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AbsenceCause, ByteSlice, CatalogMembership, ColumnNumber, ColumnSet, Count, Demand, FactAnswer,
    FactSource as _, FieldRequest, FileId, FileRelation, Flag, NamedRequest, Relation,
    RelationsItem, SourcePath, WalkError, WalkRequest,
};

/// Summary of one relation fill produced by `Reader::fill`.
pub(crate) struct FillSummary {
    /// The actual columns written by the worker.
    pub(crate) sink: ColumnSink,
    /// Dictionary resolving the worker's symbols.
    pub(crate) lookup: ryo_language::FrozenDictionary,
    /// Node positions in the reference traversal order.
    pub(crate) positions: Vec<u32>,
    /// Unknown reasons from the worker.
    pub(crate) unknowns: &'static [ryo_language::UnknownName],
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns written into the sink.
    pub(crate) columns: Count,
    /// Number of rows written into the sink.
    pub(crate) rows: Count,
}

/// Visitor recording a relation fill's `FactAnswer` and row count.
pub(crate) struct DemandVisitor<'a, W: ryo_language::Fillers> {
    /// Worker selected at visitor construction.
    pub(crate) worker: &'a W,
    /// Relation to request during the visit.
    pub(crate) relation: Relation,
    /// Demand passed to `facts.fill`.
    pub(crate) demand: Demand,
    /// Observed answer returned by `facts.fill`.
    pub(crate) answer: Option<FactAnswer>,
    /// Worker-local symbols.
    words: ryo_language::Dictionary<W::Instruments>,
    /// Written columns.
    sink: ColumnSink,
}

impl<W: ryo_language::Fillers> ryo_language::ParsedVisitServicePort<W> for DemandVisitor<'_, W> {
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        assert!(self.answer.is_none(), "one visit per file");
        self.answer =
            Some(facts.fill(self.relation, &self.demand, &mut self.words, &mut self.sink));
    }
}

/// A worker paired with the instruments used for file storage.
pub(crate) struct Reader<W: WalkProviderServicePort> {
    /// Configured Go worker.
    walk: W,
    /// File trees recording storage activity.
    trees: ryo_language::FileTreeFactory<W::Instruments>,
    /// Dictionaries recording storage activity.
    dictionaries: ryo_language::DictionaryFactory<W::Instruments>,
}

impl<W: WalkProviderServicePort> Reader<W> {
    /// Bind the worker and storage instruments before running any cases.
    pub(crate) fn new(walk: W, storage: W::Instruments) -> Self {
        Self {
            walk,
            trees: ryo_language::FileTreeFactory::new(storage.clone()),
            dictionaries: ryo_language::DictionaryFactory::new(storage),
        }
    }

    /// Runs `walk` over `source` at `path` and fills `relation` under `demand`.
    ///
    /// # Errors
    ///
    /// Propagates any `WalkError` returned by `WalkUseCase::walk`.
    pub(crate) fn fill(
        &self,
        path: SourcePath<'_>,
        source: SyntaxSource<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        let walk = &self.walk;
        let mut scratch = W::Scratch::default();
        let mut file_tree = ryo_language::FileTrees::empty(&self.trees);
        let mut tree = ryo_language::writer(&mut file_tree, W::KIND_COUNT);
        let mut visitor = DemandVisitor {
            worker: walk,
            relation,
            demand,
            answer: None,
            words: ryo_language::Dictionaries::layer(
                &self.dictionaries,
                &ryo_language::FrozenDictionary::default(),
            ),
            sink: ColumnSink::default(),
        };
        let request = WalkRequest {
            path,
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.0),
            fields: FieldRequest::Wanted,
        };
        ryo_language::walk::factory::new(walk, &mut tree, &mut scratch, &mut visitor)
            .walk(request)?;
        let answer = visitor
            .answer
            .unwrap_or(FactAnswer::Refused(AbsenceCause::NotYetRead));
        Ok(FillSummary {
            answer,
            columns: Count::from(visitor.sink.columns.len()),
            rows: Count::from(visitor.sink.columns.first().map_or(0, Vec::len)),
            lookup: ryo_language::freeze(visitor.words),
            sink: visitor.sink,
            positions: crate::fixtures::decode::dfs_order_map(&file_tree),
            unknowns: walk.unknown_reasons(),
        })
    }

    /// Request all columns of a typed relation.
    ///
    /// # Panics
    ///
    /// Panics if the worker refuses a sample.
    pub(crate) fn reading<R>(&self, path: &str, source: &str) -> FillSummary
    where
        R: RelationsItem,
        CatalogMembership: From<[R; 0]>,
    {
        let result = self.fill(
            SourcePath::from(path),
            SyntaxSource(source.as_bytes()),
            R::relation(),
            all_columns(Count::from(R::columns().len())),
        );
        let Ok(summary) = result else {
            panic!("sample walk failed")
        };
        assert_eq!(
            summary.answer,
            FactAnswer::Answered(ryo_language::FillExtent::Asked)
        );
        assert_eq!(usize::from(summary.columns), R::columns().len());
        for column in &summary.sink.columns {
            assert_eq!(column.len(), usize::from(summary.rows));
        }
        summary
    }

    /// Decode every written cell using the same numbering as the pinned fixture.
    pub(crate) fn fixture<R>(
        &self,
        path: &str,
        source: &str,
    ) -> Vec<Vec<crate::fixtures::decode::Cell>>
    where
        R: RelationsItem,
        CatalogMembership: From<[R; 0]>,
    {
        let summary = self.reading::<R>(path, source);
        crate::fixtures::reading::reading::<R>(&summary, path, source)
    }
}

/// Visitor probing an unsupported named relation request.
pub(crate) struct UnsupportedNamedVisitor<'a, W> {
    /// Worker selected at visitor construction.
    pub(crate) worker: &'a W,
    /// Unknown relation descriptor sent to `FactSource::named`.
    pub(crate) unknown: FileRelation,
    /// Whether `WalkError::Unsupported` was returned.
    pub(crate) unsupported: Flag,
}

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for UnsupportedNamedVisitor<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let results = facts.named(
            NamedRequest {
                relations: &[&self.unknown],
                words: &mut words,
            },
            &mut [&mut sink],
        );
        self.unsupported = if matches!(results.as_slice(), [Err(WalkError::Unsupported)]) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
}

/// Convenience helper constructing a `Demand::Columns` over `0..count`.
#[must_use = "constructs a Demand::Columns covering the requested column ordinals"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let limit = u32::try_from(usize::from(count)).unwrap_or(u32::MAX);
    let cols: Vec<ColumnNumber> = (0_u32..limit).map(ColumnNumber::from).collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}
