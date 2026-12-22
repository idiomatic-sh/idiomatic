//! Test support for the JSON `walk` use case: column sink, full-column demand builder, and walk runner.
use crate::fixtures::contract::{ColumnSink, QuietKit};
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FactsServicePort, FileFactsServicePort, NamedFillServicePort as _,
    WorkerFactsServicePort as _,
};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Summary of one relation fill produced by `FillProbe`.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Fixture node numbers by tree storage position.
    pub(crate) preorder: Vec<u32>,
    /// Columns in catalog order, before decoding.
    pub(crate) sink: ColumnSink,
    /// Dictionary containing the symbols written during this fill.
    pub(crate) lookup: Dictionary,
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
struct SingleFillVisitor<'a, W, I> {
    /// Instruments for dictionary storage.
    storage: I,
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Relation to fill.
    relation: Relation,
    /// Column demand.
    demand: &'a Demand,
    /// Captured summary after the fill.
    summary: Option<FillSummary>,
}

impl<I: Instruments, W: FillersServicePort<Instruments = I>> ParsedVisitServicePort<W>
    for SingleFillVisitor<'_, W, I>
{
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
        let bound = bind(&policies, self.worker);
        let mut facts = bound.open(file.model);

        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(self.storage.clone()),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let answer = bind_sink(&mut facts, &mut sink).fill(self.relation, self.demand, &mut words);
        let columns = Count::from(sink.columns.len());
        let rows = Count::from(sink.columns.first().map_or(0, Vec::len));
        self.summary = Some(FillSummary {
            answer,
            columns,
            rows,
            sink,
            preorder: fixture_nodes(file.tree),
            lookup: words,
        });
    }
}

/// Bind the worker and storage before walking a sample.
pub(crate) struct FillProbe<'a, W, I> {
    /// Worker under test.
    walk: &'a W,
    /// Instruments for tree and dictionary storage.
    storage: I,
}

impl<'a, W: WalkProviderServicePort<Instruments = I>, I: Instruments> FillProbe<'a, W, I> {
    /// Select the worker and the storage kit independently.
    pub(crate) fn new(walk: &'a W, storage: I) -> Self {
        Self { walk, storage }
    }

    /// Walk the file and capture the requested relation.
    pub(crate) fn fill(
        self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        relation: Relation,
        demand: &Demand,
    ) -> Result<FillSummary, WalkError> {
        let walk = self.walk;
        let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(self.storage.clone()));
        let builder = TreeRead::writer(&mut tree, W::KIND_COUNT);
        let mut scratch = walk.parser_scratch();
        let request = WalkRequest {
            path,
            file: FileId::from(0_u32),
            source,
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        let mut visitor = SingleFillVisitor {
            worker: walk,
            storage: self.storage,
            relation,
            demand,
            summary: None,
        };
        W::UseCase::from((walk, &mut *builder, &mut scratch, &mut visitor)).walk(request)?;
        visitor.summary.ok_or(WalkError::Unsupported)
    }
}

/// Visitor probing `FactSource::named` for an unsupported named relation.
pub(crate) struct UnsupportedNamedVisitor<'a, W> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Named relation to request.
    pub(crate) unknown: FileRelation,
    /// Raised when `FactSource::named` returns `[Err(WalkError::Unsupported)]`.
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
        let bound = bind(&policies, self.worker);
        let mut facts = bound.open(file.model);

        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let relations = [&self.unknown];
        let req = NamedRequest {
            relations: &relations,
            words: &mut words,
        };
        let answers = bind_named(&mut facts, &mut [&mut sink]).named(req);
        if matches!(answers.0.as_slice(), [Err(WalkError::Unsupported)]) {
            self.unsupported = Flag::Raised;
        }
    }
}

/// Records how many complete ordinal passes a visit performs.
#[derive(Clone, Debug, Default)]
pub(crate) struct OrdinalPasses(Arc<AtomicUsize>);

impl Instruments for OrdinalPasses {
    type Start = PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if <&str>::from(start) == "ryo_json::domain::walked_values::service::FileViews.places" {
            let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

/// Bind one instrumented worker for the repeated ordinal checks.
pub(super) struct OrdinalVisitor<'a, W> {
    /// Worker under test.
    pub(super) worker: &'a W,
    /// Observe the worker's ordinal passes.
    pub(super) probe: &'a OrdinalPasses,
}

impl<W: FillersServicePort<Instruments = OrdinalPasses>> ParsedVisitServicePort<W>
    for OrdinalVisitor<'_, W>
{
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
        let bound = bind(&policies, self.worker);
        let mut facts = bound.open(file.model);

        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(self.probe.clone()),
            &FrozenDictionary::default(),
        );
        let before = self.probe.0.load(Ordering::Relaxed);
        for (relation, passes) in [
            (Relation::Comment, 0),
            (Relation::Entry, 1),
            (Relation::Mapping, 1),
            (Relation::SequenceElement, 1),
        ] {
            let mut sink = ColumnSink::default();
            let answer =
                bind_sink(&mut facts, &mut sink).fill(relation, &Demand::Exists, &mut words);
            assert!(matches!(answer, FactAnswer::Answered(FillExtent::Asked)));
            assert_eq!(self.probe.0.load(Ordering::Relaxed), before + passes);
        }
    }
}

/// The typed references number nodes and tokens together in depth-first source order.
fn fixture_nodes(tree: &FileColumns) -> Vec<u32> {
    let mut preorder = vec![u32::MAX; usize::from(ryo_language::FileSummary::from(tree).elements)];
    let mut stack = Vec::new();
    if !preorder.is_empty() {
        stack.push(Position::from(0_u32));
    }
    let mut next = 0_u32;
    while let Some(position) = stack.pop() {
        let index = usize::try_from(u32::from(position)).unwrap_or(usize::MAX);
        let Some(slot) = preorder.get_mut(index) else {
            panic!("unknown position {index}");
        };
        assert_eq!(*slot, u32::MAX, "node visited twice");
        *slot = next;
        next += 1;
        stack.extend(
            Element::from((tree, position))
                .children
                .iter()
                .rev()
                .copied(),
        );
    }
    preorder
}

fn bind_sink<'a, F>(facts: &'a mut F, sink: &'a mut ColumnSink) -> F::Fill<'a, ColumnSink>
where
    F: FileFactsServicePort,
{
    F::Fill::from((facts, sink))
}
fn bind<'a, W, F>(factory: &'a F, worker: &'a W) -> F::Session<'a, W>
where
    W: FillersServicePort,
    F: FactsServicePort<W::Instruments>,
{
    F::Session::from((factory, worker))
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
