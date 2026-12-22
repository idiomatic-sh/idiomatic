//! Test support for the per-file `walk` use case including failed syntax reads
//! and helper visitor for exercising `WalkUseCase::walk`.
use crate::domain::syntax::types::Directive;
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types::LiteralDecoder;
use crate::domain::syntax::types::ParserScratch;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts::{RustLanguageInputs, RustSyntaxInputs};
use crate::outbound::syntax::fixtures::fake::FailedSession;
use crate::outbound::syntax::interface::SyntaxOutboundPort as RustSyntaxOutboundPort;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::RelationsItem as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as SyntaxReadServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkScratchServicePort as _, WalkServicePort as _,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// An application that excludes every source from native processing.
struct DeclineFiles;

impl LanguageServicePort for DeclineFiles {
    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }
}

/// Keep the production walk's exact collaborators except for the source selection policy.
pub(crate) fn declining_walk() -> impl WalkProviderServicePort {
    crate::fixtures::contracts::build_worker(
        QuietKit,
        RustLanguageInputs {
            lookup: FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
            language: DeclineFiles,
        },
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            crate::fixtures::contracts::columns(QuietKit),
        ),
        crate::fixtures::contracts::columns(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
        crate::fixtures::contracts::scopes(QuietKit),
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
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
pub(crate) fn failing_walk_with<I>(instruments: I) -> impl WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    crate::fixtures::contracts::worker_with_syntax(
        instruments.clone(),
        RustLanguageInputs {
            lookup: FileTrees::lookup(&ryo_provider_fixtures::trees(instruments.clone())).clone(),
            language: crate::domain::language::factory::new(instruments.clone()),
        },
        crate::fixtures::contracts::file_view(
            instruments.clone(),
            ryo_provider_fixtures::dictionaries(instruments.clone()),
            crate::fixtures::contracts::columns(instruments.clone()),
        ),
        crate::fixtures::contracts::columns(instruments.clone()),
        ryo_provider_fixtures::cells(instruments.clone()),
        crate::fixtures::contracts::scopes(instruments.clone()),
        RustSyntaxInputs {
            syntax: FailingSyntax,

            decoded: ryo_language::author::concepts::decoded::factory::new(instruments),
        },
    )
}

/// Syntax port double that always fails with `WalkError::Library`.
pub(crate) struct FailingSyntax;
impl AsRef<SourceWords> for FailingSyntax {
    fn as_ref(&self) -> &SourceWords {
        &SourceWords::Undeclared
    }
}

impl RustSyntaxOutboundPort for FailingSyntax {
    type Native<'a, F: FieldsServicePort + 'a, V: SyntaxVisitServicePort + 'a> = FailedSession;
    fn fact(
        &self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _property: SyntaxProperty,
    ) -> SyntaxValue {
        SyntaxValue::Absent
    }
    fn directives(
        &self,
        _source: ByteSlice<'_>,
        _annotations: &[ScopedAnnotation],
        facts: &mut Vec<Directive>,
    ) {
        facts.clear();
    }
    fn string_decoder(&self) -> LiteralDecoder {
        crate::outbound::syntax::adapters::ra_ap_syntax::fixtures::decoder()
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
}

impl<I: Instruments> SyntaxOutboundPort<I> for FailingSyntax {
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = FailingSyntax;
}

impl<Tree: TreeRead> From<(&FailingSyntax, &mut Tree, &mut ParserScratch)> for FailingSyntax {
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
pub(crate) fn failing_walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    failing_walk_with(QuietKit)
}

/// Summary of one relation fill produced by `FillProbe`.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Rows returned by the shared typed collector.
    pub(crate) values: Vec<Vec<u64>>,
    /// Map column positions to the traversal order used by the fixture.
    pub(crate) order: Vec<u32>,
    /// Partial reports delivered by the typed reader.
    pub(crate) partial: bool,
    /// Frozen worker words after the relation has filled its columns.
    pub(crate) lookup: Dictionary,
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: Fill,
    /// Number of columns written into the sink.
    pub(crate) columns: Count,
    /// Number of rows written into the sink.
    pub(crate) rows: Count,
}

/// Visitor recording a relation fill's `Fill` and row count.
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
    pub(crate) answer: Option<Fill>,
    /// Captured rows, column count and partial reports.
    values: Vec<Vec<u64>>,
    columns: Count,
    partial: bool,
}

impl<I: Instruments, W: Fillers<Instruments = I>> ParsedVisitServicePort<W>
    for DemandVisitor<'_, W>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        assert!(self.answer.is_none(), "one visit per file");
        let mut rows = ryo_provider_fixtures::collect(self.worker.instruments().clone());
        macro_rules! collect {
            ($( $method:ident: $relation:ident; )*) => {
                match self.relation{
                    $( Relation::$relation=>{
                        self.columns=Count::from(ryo_language::$relation::TYPED_COLUMNS.len());
                        self.worker.$method(file.model,&mut self.words,&self.demand,&mut rows)
                    } )*
                    other=>panic!("unregistered test reader {other:?}"),
                }
            };
        }
        self.answer = Some(each_reader!(collect));
        self.partial = !rows.raw_partials().is_empty() || !rows.raw_partials_at().is_empty();
        if let Some(values) = rows.rows().get(&self.relation) {
            self.values.clone_from(values);
        }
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
            values: Vec::new(),
            columns: Count::default(),
            partial: false,
        };
        let request = WalkRequest {
            path,
            file: FileId::from(0_u32),
            source,
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        let result = W::UseCase::from((self.walk, tree, &mut scratch, &mut visitor)).walk(request);
        scratch.reset_after_file();
        result?;
        Ok(FillSummary {
            answer: visitor.answer.expect("one visit per file"),
            columns: visitor.columns,
            rows: Count::from(visitor.values.len()),
            values: visitor.values,
            order: crate::outbound::syntax::fixtures::contract::traversal_ids(self.tree.as_ref()),
            partial: visitor.partial,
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

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W>
    for UnsupportedNamedVisitor<'_, W>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let NamedFills::Provider(fill_named) = self.worker.named() else {
            panic!("Rust exposes mention")
        };
        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let results = fill_named(
            self.worker,
            file.model,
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

pub(crate) fn bind_sink<'a, F>(
    facts: &'a mut F,
    sink: &'a mut ColumnSink,
) -> F::Fill<'a, ColumnSink>
where
    F: FileFactsServicePort,
{
    F::Fill::from((facts, sink))
}
