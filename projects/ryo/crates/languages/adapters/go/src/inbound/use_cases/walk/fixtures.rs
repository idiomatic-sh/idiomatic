//! Test support for the per-file `walk` use case: helper visitor for exercising `WalkServicePort::walk`.

use crate::fixtures::contract::{ColumnSink, QuietKit};
use ryo_language::AbsenceCause;
use ryo_language::CatalogMembership;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::UnknownName;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort, NamedFillServicePort as _,
};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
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
pub(crate) struct DemandVisitor<'a, W: FillersServicePort> {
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

impl<W: FillersServicePort> ParsedVisitServicePort<W> for DemandVisitor<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = ryo_language::connection::concepts::facts::factory::new(
            ryo_language::connection::concepts::filler_writer::factory::new(
                ryo_provider_fixtures::cells(self.worker.instruments().clone()),
                self.worker.instruments().clone(),
            ),
            self.worker.instruments().clone(),
        );
        let bound = crate::fixtures::contracts::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);
        assert!(self.answer.is_none(), "one visit per file");
        self.answer = Some(bind_sink(&mut facts, &mut self.sink).fill(
            self.relation,
            &self.demand,
            &mut self.words,
        ));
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
    /// Propagates any `WalkError` returned by `WalkServicePort::walk`.
    pub(crate) fn fill(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        let walk = &self.walk;
        let mut scratch = walk.parser_scratch();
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
            fills: FillDemand::Unwanted,
        };
        W::UseCase::from((walk, tree, &mut scratch, &mut visitor)).walk(request)?;
        let answer = visitor
            .answer
            .unwrap_or(FactAnswer::Refused(AbsenceCause::NotYetRead));
        Ok(FillSummary {
            answer,
            columns: Count::from(visitor.sink.columns.len()),
            rows: Count::from(visitor.sink.columns.first().map_or(0, Vec::len)),
            lookup: visitor.words,
            sink: visitor.sink,
            positions: crate::lib_test::observe::dfs_order_map(file_tree.as_ref()),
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
            R::RELATION,
            all_columns(Count::from(R::TYPED_COLUMNS.len())),
        );
        let Ok(summary) = result else {
            panic!("sample walk failed")
        };
        assert_eq!(
            summary.answer,
            FactAnswer::Answered(ryo_language::connection::types::FillExtent::Asked)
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

impl<W: FillersServicePort<Instruments = QuietKit>> ParsedVisitServicePort<W>
    for UnsupportedNamedVisitor<'_, W>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = ryo_language::connection::concepts::facts::factory::new(
            ryo_language::connection::concepts::filler_writer::factory::new(
                ryo_provider_fixtures::cells(*self.worker.instruments()),
                *self.worker.instruments(),
            ),
            *self.worker.instruments(),
        );
        let bound = crate::fixtures::contracts::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);
        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let results = bind_named(&mut facts, &mut [&mut sink]).named(NamedRequest {
            relations: &[&self.unknown],
            words: &mut words,
        });
        self.unsupported = if matches!(results.0.as_slice(), [Err(WalkError::Unsupported)]) {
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

fn bind_sink<'a, F>(facts: &'a mut F, sink: &'a mut ColumnSink) -> F::Fill<'a, ColumnSink>
where
    F: FileFactsServicePort,
{
    F::Fill::from((facts, sink))
}
fn bind_named<'a, 'b, F>(
    facts: &'a mut F,
    sinks: &'a mut [&'b mut ColumnSink],
) -> F::Named<'a, 'b, ColumnSink>
where
    F: FileFactsServicePort,
{
    F::Named::from((facts, sinks))
}
