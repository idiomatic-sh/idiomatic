//! Test support for the per-file `walk` use case: helper visitor for exercising `WalkUseCase::walk`.
use crate::fixtures::contract::{ColumnSink, QuietKit};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AbsenceCause, ByteSlice, CatalogMembership, ColumnNumber, ColumnSet, Count, Demand,
    Dictionaries, Dictionary, FactAnswer, FactSource as _, FieldRequest, FileId, FileRelation,
    FileTrees, Fillers, Flag, FrozenDictionary, NamedRequest, ParsedFile, ParsedVisitServicePort,
    Relation, RelationsItem, SourcePath, TreeRead, UnknownName, WalkError, WalkRequest,
};

/// Summary of one relation fill produced by `Reader::fill`.
pub(crate) struct FillSummary {
    /// The actual columns written by the worker.
    pub(crate) sink: ColumnSink,
    /// Dictionary resolving the worker's symbols.
    pub(crate) lookup: Dictionary,
    /// Node positions in the reference traversal order.
    pub(crate) positions: Vec<u32>,
    /// Unknown reasons from the worker.
    pub(crate) unknowns: &'static [UnknownName],
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns written into the sink.
    pub(crate) columns: Count,
    /// Number of rows written into the sink.
    pub(crate) rows: Count,
}

/// Visitor recording a relation fill's `FactAnswer` and row count.
pub(crate) struct DemandVisitor<'a, W: Fillers> {
    /// Worker selected at visitor construction.
    pub(crate) worker: &'a W,
    /// Relation to request during the visit.
    pub(crate) relation: Relation,
    /// Demand passed to `facts.fill`.
    pub(crate) demand: Demand,
    /// Observed answer returned by `facts.fill`.
    pub(crate) answer: Option<FactAnswer>,
    /// Worker-local symbols.
    words: Dictionary,
    /// Written columns.
    sink: ColumnSink,
}

impl<W: Fillers> ParsedVisitServicePort<W> for DemandVisitor<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        assert!(self.answer.is_none(), "one visit per file");
        self.answer =
            Some(facts.fill(self.relation, &self.demand, &mut self.words, &mut self.sink));
    }
}

/// A worker paired with the instruments used for file storage.
pub(crate) struct Reader<W: WalkProviderServicePort, D, T> {
    /// Configured Go worker.
    walk: W,
    /// File trees recording storage activity.
    trees: T,
    /// Dictionaries recording storage activity.
    dictionaries: D,
}

impl<W: WalkProviderServicePort, D: Dictionaries, T: FileTrees> Reader<W, D, T> {
    /// Bind the worker and storage instruments before running any cases.
    pub(crate) fn new(dictionaries: D, walk: W, trees: T) -> Self {
        Self {
            walk,
            trees,
            dictionaries,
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
        source: ByteSlice<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        let walk = &self.walk;
        let mut scratch = W::Scratch::default();
        let mut file_tree = FileTrees::empty(&self.trees);
        let tree = TreeRead::writer(&mut file_tree, W::KIND_COUNT);
        let mut visitor = DemandVisitor {
            worker: walk,
            relation,
            demand,
            answer: None,
            words: Dictionaries::layer(&self.dictionaries, &FrozenDictionary::default()),
            sink: ColumnSink::default(),
        };
        let request = WalkRequest {
            path,
            file: FileId::from(0_u32),
            source,
            fields: FieldRequest::Wanted,
        };
        ryo_language::walk::factory::new(walk, tree, &mut scratch, &mut visitor).walk(request)?;
        let answer = visitor
            .answer
            .unwrap_or(FactAnswer::Refused(AbsenceCause::NotYetRead));
        Ok(FillSummary {
            answer,
            columns: Count::from(visitor.sink.columns.len()),
            rows: Count::from(visitor.sink.columns.first().map_or(0, Vec::len)),
            lookup: visitor.words,
            sink: visitor.sink,
            positions: crate::fixtures::decode::dfs_order_map(file_tree.as_ref()),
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
            ByteSlice::from(source.as_bytes()),
            R::relation(),
            all_columns(Count::from(R::TYPED_COLUMNS.len())),
        );
        let Ok(summary) = result else {
            panic!("sample walk failed")
        };
        assert_eq!(
            summary.answer,
            FactAnswer::Answered(ryo_language::FillExtent::Asked)
        );
        assert_eq!(usize::from(summary.columns), R::TYPED_COLUMNS.len());
        for column in &summary.sink.columns {
            assert_eq!(column.len(), usize::from(summary.rows));
        }
        summary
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

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W>
    for UnsupportedNamedVisitor<'_, W>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut words = Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &FrozenDictionary::default(),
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
