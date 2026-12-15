//! Test support for the per-file `walk` use case: fake syntax port returning `WalkError::Library`
//! and helper visitor for exercising `WalkUseCase::walk`.

use crate::domain::syntax::types::ParserScratch;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AbsenceCause, ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource as _,
    FieldRequest, FileId, FileRelation, Flag, Instruments, MeasurementCount, NamedRequest,
    OutcomeName, PointName, Relation, SourcePath, SourceWords, WalkError, WalkRequest,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// An application that excludes every source from native processing.
struct DeclineFiles;

impl ryo_language::walk::interface::LanguageServicePort for DeclineFiles {
    fn recognizes(&self, _path: SourcePath<'_>) -> ryo_language::Recognition {
        ryo_language::Recognition::Declines
    }
}

/// Keep the production walk's exact collaborators except for the source selection policy.
pub(crate) fn declining_walk() -> impl WalkProviderServicePort {
    crate::fixtures::contracts::build_worker(
        QuietKit,
        crate::fixtures::contracts::RustLanguageInputs {
            lookup: ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                QuietKit,
            ))
            .clone(),
            language: DeclineFiles,
        },
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::factory::new(QuietKit, ryo_language::CellsService),
        ryo_language::DecodedService,
    )
}

/// Thread-safe `Instruments` spy counting enter/leave pairs for error-path span-balance tests.
#[derive(Clone, Debug, Default)]
pub(crate) struct CountingKit {
    /// Record only this point when a unit case targets one call boundary.
    pub(crate) point: Option<PointName>,
    /// Count of `enter` calls recorded.
    pub(crate) enters: Arc<AtomicUsize>,
    /// Total number of elements reported at the selected point.
    pub(crate) elements: Arc<AtomicUsize>,
    /// Count of `leave` calls recorded.
    pub(crate) leaves: Arc<AtomicUsize>,
}

impl Instruments for CountingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> PointName {
        if self.point.is_none_or(|selected| selected == point) {
            let _prev = self.enters.fetch_add(1, Ordering::Relaxed);
        }
        point
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if self.point.is_none_or(|selected| selected == start) {
            let _prev = self.leaves.fetch_add(1, Ordering::Relaxed);
            for count in counts {
                if <&str>::from(count.name) == "elements" {
                    let amount = usize::try_from(u64::from(count.value)).expect("small fixture");
                    let _prior = self.elements.fetch_add(amount, Ordering::Relaxed);
                }
            }
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Builds a walk wired with `FailingSyntax` and a caller-provided `Instruments` spy.
#[must_use = "constructs a walk wired with a failing syntax double and measuring kit"]
pub(crate) fn failing_walk_with<I>(
    instruments: I,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    crate::fixtures::contracts::worker_with_syntax(
        instruments.clone(),
        crate::fixtures::contracts::RustLanguageInputs {
            lookup: ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                instruments.clone(),
            ))
            .clone(),
            language: crate::domain::language::factory::new(instruments.clone()),
        },
        crate::fixtures::contracts::file_view(
            instruments.clone(),
            ryo_language::testing::dictionaries::factory::new(instruments.clone()),
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::factory::new(instruments, ryo_language::CellsService),
        crate::fixtures::contracts::RustSyntaxInputs {
            syntax: FailingSyntax,
            source_words: SourceWords::Undeclared,
            decoded: ryo_language::DecodedService,
        },
    )
}

/// Syntax port double that always fails with `WalkError::Library`.
pub(crate) struct FailingSyntax;

impl<I: Instruments> SyntaxOutboundPort<I> for FailingSyntax {
    type Scratch = ParserScratch;
    type Reader<'a, Tree: ryo_language::TreeRead> = FailingSyntax;
}

impl<Tree: ryo_language::TreeRead> From<(&FailingSyntax, &mut Tree, &mut ParserScratch)>
    for FailingSyntax
{
    fn from(_: (&FailingSyntax, &mut Tree, &mut ParserScratch)) -> Self {
        Self
    }
}

impl SyntaxReadServicePort for FailingSyntax {
    fn read(&mut self, _request: &WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Library)
    }
}

/// Builds a walk wired with `FailingSyntax` to test `WalkError::Library` propagation.
#[must_use = "constructs a walk wired with a failing syntax double for unit tests"]
pub(crate) fn failing_walk() -> impl WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
> {
    failing_walk_with(QuietKit)
}

/// Summary of one relation fill produced by `FillProbe`.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// The actual written cells and the dictionary that resolves their symbols.
    pub(crate) sink: ColumnSink,
    /// Frozen worker words after the relation has filled its columns.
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
    /// Keep the written columns for the typed fixture assertions.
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
        assert!(self.answer.is_none(), "one visit per file");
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
                &ryo_language::FrozenDictionary::default(),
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
