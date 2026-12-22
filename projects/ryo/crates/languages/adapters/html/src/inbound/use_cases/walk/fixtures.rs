//! Test support for the per-file `walk` use case: fake syntax port returning `WalkError::Library`,
//! span-balance spy kit, and helper visitors for exercising `WalkUseCase::walk`.
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::lib_test::wiring;
use ryo_language::AbsenceCause;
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
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};

use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as SyntaxReadServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Thread-safe `Instruments` spy counting enter/leave pairs for error-path span-balance tests.
#[derive(Clone, Debug, Default)]
pub(crate) struct CountingKit {
    /// Restrict successful walks to the requested production point.
    pub(crate) selected: Option<PointName>,
    /// Count of `enter` calls recorded.
    pub(crate) enters: Arc<AtomicUsize>,
    /// Count of `leave` calls recorded.
    pub(crate) leaves: Arc<AtomicUsize>,
}

impl Instruments for CountingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> PointName {
        if self.selected.is_none_or(|selected| selected == point) {
            let _prev = self.enters.fetch_add(1, Ordering::Relaxed);
        }
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if self.selected.is_none_or(|selected| selected == start) {
            let _prev = self.leaves.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Syntax port double that always fails with `WalkError::Library`.
pub(crate) struct FailingSyntax;

impl<I: Instruments> SyntaxOutboundPort<I> for FailingSyntax {
    type Scratch = ();
    fn scratch(&self) {}
    type Reader<'a, Tree: TreeRead> = FailingReader;
}

/// Simulates a library failure before any tree events can be written.
pub(crate) struct FailingReader;

impl<Tree: TreeRead> From<(&FailingSyntax, &mut Tree, &mut ())> for FailingReader {
    fn from(_: (&FailingSyntax, &mut Tree, &mut ())) -> Self {
        Self
    }
}

impl SyntaxReadServicePort for FailingReader {
    fn read(&mut self, _request: &WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Library)
    }
}

/// Builds a walk wired with `FailingSyntax` and a caller-provided `Instruments` spy.
#[must_use = "returns a walk wired with FailingSyntax and the given spy kit"]
pub(crate) fn failing_walk_with<I>(instruments: I) -> impl WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    let words = ryo_provider_fixtures::dictionaries(instruments.clone());
    let lookup = FileTrees::lookup(&ryo_provider_fixtures::trees(instruments.clone())).clone();
    super::factory::new(
        instruments.clone(),
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_provider_fixtures::cells(instruments.clone()),
                source: wiring::source(instruments.clone()),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    instruments.clone(),
                    words.clone(),
                    ryo_provider_fixtures::cells(instruments.clone()),
                ),
                relations: wiring::base_roles(instruments),
            },
            constructors: (
                |_, _, _| FailingSyntax,
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                super::readers::fills::factory::new,
                crate::domain::file_view::factory::new,
                crate::domain::bases::factory::new,
                crate::domain::buffers::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}

/// Builds a walk wired with `FailingSyntax` to test `WalkError::Library` propagation.
#[must_use = "returns a walk wired with FailingSyntax"]
pub(crate) fn failing_walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    failing_walk_with(QuietKit)
}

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
    /// Number of columns written into the sink.
    pub(crate) columns: Count,
    /// Number of rows written into the sink.
    pub(crate) rows: Count,
}

/// Visitor recording a relation fill's `FactAnswer` and row count.
pub(crate) struct DemandVisitor<'a, W> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Worker words selected by the fixture.
    words: Dictionary,
    /// Relation to request during the visit.
    pub(crate) relation: Relation,
    /// Demand passed to `facts.fill`.
    pub(crate) demand: Demand,
    /// Observed answer returned by `facts.fill`.
    pub(crate) answer: Option<FactAnswer>,
    /// The columns written by this visit.
    sink: ColumnSink,
}

impl<I: Instruments, W: FillersServicePort<Instruments = I>> ParsedVisitServicePort<W>
    for DemandVisitor<'_, W>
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

        self.answer = Some(bind_sink(&mut facts, &mut self.sink).fill(
            self.relation,
            &self.demand,
            &mut self.words,
        ));
    }
}

/// Bind each test walk to a worker tree and dictionary before walking the file.
pub(crate) struct FillProbe<'a, W, T> {
    /// Walk under test.
    walk: &'a W,
    /// Tree storage for the worker.
    tree: T,
    /// Words for the fill.
    words: Dictionary,
}

impl<'a, W: WalkProviderServicePort, T: TreeRead> FillProbe<'a, W, T> {
    /// Compose a single-file fixture with one selected kit.
    pub(crate) fn new(walk: &'a W, kit: W::Instruments, tree: T) -> Self {
        Self {
            walk,
            tree,
            words: Dictionaries::layer(
                &ryo_provider_fixtures::dictionaries(kit),
                &FrozenDictionary::default(),
            ),
        }
    }
    /// Run the walk and collect the selected relation.
    pub(crate) fn fill(
        mut self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        let mut scratch = self.walk.parser_scratch();
        let tree = TreeRead::writer(&mut self.tree, W::KIND_COUNT);
        let mut visitor = DemandVisitor {
            worker: self.walk,
            words: self.words,
            relation,
            demand,
            answer: None,
            sink: ColumnSink::default(),
        };
        let request = WalkRequest {
            path,
            file: FileId::from(0_u32),
            source,
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        W::UseCase::from((self.walk, tree, &mut scratch, &mut visitor)).walk(request)?;
        let answer = visitor
            .answer
            .unwrap_or(FactAnswer::Refused(AbsenceCause::NotYetRead));
        Ok(FillSummary {
            answer,
            columns: Count::from(visitor.sink.columns.len()),
            rows: Count::from(visitor.sink.columns.first().map_or(0, Vec::len)),
            preorder: fixture_nodes(self.tree.as_ref()),
            sink: visitor.sink,
            lookup: visitor.words,
        })
    }
}
/// Visitor probing an unsupported named relation request.
pub(crate) struct UnsupportedNamedVisitor<'a, W> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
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
        let bound = bind(&policies, self.worker);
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
#[must_use = "returns the full column demand for the requested relation width"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let limit = u32::try_from(usize::from(count)).unwrap_or(u32::MAX);
    let cols: Vec<ColumnNumber> = (0_u32..limit).map(ColumnNumber::from).collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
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
