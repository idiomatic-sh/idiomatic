//! Test support for the per-file `walk` use case: fake syntax port returning `WalkError::Library`,
//! span-balance spy kit, and helper visitors for exercising `WalkUseCase::walk`.

use crate::domain::file_view::types::HtmlScratch;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AbsenceCause, ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource as _,
    FieldRequest, FileId, FileRelation, Flag, FrozenDictionary, Instruments, MeasurementCount,
    NamedRequest, OutcomeName, PointName, Relation, SourcePath, WalkError, WalkRequest,
};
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
    type Reader<'a, Tree: ryo_language::TreeRead> = FailingReader;
}

/// Simulates a library failure before any tree events can be written.
pub(crate) struct FailingReader;

impl<Tree: ryo_language::TreeRead> From<(&FailingSyntax, &mut Tree, &mut ())> for FailingReader {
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
pub(crate) fn failing_walk_with<I>(
    instruments: I,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = HtmlScratch>
where
    I: Instruments,
{
    let words = ryo_language::testing::dictionaries::factory::new(instruments.clone());
    let lookup = ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
        instruments.clone(),
    ))
    .clone();
    super::factory::new(
        instruments.clone(),
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(instruments.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(instruments.clone(), words.clone()),
                relations:ryo_language::BaseRoles{ links:ryo_language::TargetsService,base:ryo_language::author::concepts::targets::service::TargetResolutionService::owned(instruments)},
            },
            constructors: (
                |_,_,_|FailingSyntax,
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                super::readers::fills::factory::new,
                crate::domain::file_view::factory::new,
                crate::domain::bases::factory::new,

                crate::factory::build_readers,
            ),
        },
    )
}

/// Builds a walk wired with `FailingSyntax` to test `WalkError::Library` propagation.
#[must_use = "returns a walk wired with FailingSyntax"]
pub(crate) fn failing_walk()
-> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = HtmlScratch> {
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
    pub(crate) lookup: ryo_language::Dictionary,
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
    words: ryo_language::Dictionary,
    /// Relation to request during the visit.
    pub(crate) relation: Relation,
    /// Demand passed to `facts.fill`.
    pub(crate) demand: Demand,
    /// Observed answer returned by `facts.fill`.
    pub(crate) answer: Option<FactAnswer>,
    /// The columns written by this visit.
    sink: ColumnSink,
}

impl<I: Instruments, W: ryo_language::Fillers<Instruments = I>>
    ryo_language::ParsedVisitServicePort<W> for DemandVisitor<'_, W>
{
    fn visit<'file>(&mut self, file: ryo_language::ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        self.answer =
            Some(facts.fill(self.relation, &self.demand, &mut self.words, &mut self.sink));
    }
}

/// Bind each test walk to a worker tree and dictionary before walking the file.
pub(crate) struct FillProbe<'a, W, T> {
    /// Walk under test.
    walk: &'a W,
    /// Tree storage for the worker.
    tree: T,
    /// Words for the fill.
    words: ryo_language::Dictionary,
}

impl<'a, W: WalkProviderServicePort, T: ryo_language::TreeRead> FillProbe<'a, W, T> {
    /// Compose a single-file fixture with one selected kit.
    pub(crate) fn new(walk: &'a W, kit: W::Instruments, tree: T) -> Self {
        Self {
            walk,
            tree,
            words: ryo_language::Dictionaries::layer(
                &ryo_language::testing::dictionaries::factory::new(kit),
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
        let mut scratch = W::Scratch::default();
        let tree = ryo_language::TreeRead::writer(&mut self.tree, W::KIND_COUNT);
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
        };
        ryo_language::walk::factory::new(self.walk, tree, &mut scratch, &mut visitor)
            .walk(request)?;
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

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for UnsupportedNamedVisitor<'_, W>
{
    fn visit<'file>(&mut self, file: ryo_language::ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut words = ryo_language::Dictionaries::layer(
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
#[must_use = "returns the full column demand for the requested relation width"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let limit = u32::try_from(usize::from(count)).unwrap_or(u32::MAX);
    let cols: Vec<ColumnNumber> = (0_u32..limit).map(ColumnNumber::from).collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// The typed references number nodes and tokens together in depth-first source order.
fn fixture_nodes(tree: &ryo_language::FileColumns) -> Vec<u32> {
    let mut preorder = vec![u32::MAX; usize::from(ryo_language::FileSummary::from(tree).elements)];
    let mut stack = Vec::new();
    if !preorder.is_empty() {
        stack.push(ryo_language::Position::from(0_u32));
    }
    let mut next = 0_u32;
    while let Some(position) = stack.pop() {
        let index = usize::try_from(u32::from(position)).unwrap_or(usize::MAX);
        let slot = preorder
            .get_mut(index)
            .unwrap_or_else(|| panic!("unknown position {index}"));
        assert_eq!(*slot, u32::MAX, "node visited twice");
        *slot = next;
        next += 1;
        stack.extend(
            ryo_language::Element::from((tree, position))
                .children
                .iter()
                .rev()
                .copied(),
        );
    }
    preorder
}
