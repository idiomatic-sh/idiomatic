//! Test support for the per-file `walk` use case: fake syntax port returning `WalkError::Library`
//! and helper visitors for exercising `WalkUseCase::walk`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{Decodings, ParserScratch, TomlWalk};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AbsenceCause, ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource as _,
    FieldRequest, FileId, FileRelation, FileTreeWriter, Flag, Instruments, MeasurementCount,
    NamedRequest, OutcomeName, PointName, Relation, SourcePath, WalkError, WalkRequest,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Thread-safe `Instruments` spy counting enter/leave pairs for error-path span-balance tests.
#[derive(Clone, Debug, Default)]
pub(crate) struct CountingKit {
    /// Count of `enter` calls recorded.
    pub(crate) enters: Arc<AtomicUsize>,
    /// Count of `leave` calls recorded.
    pub(crate) leaves: Arc<AtomicUsize>,
}

impl Instruments for CountingKit {
    type Start = ();

    fn enter(&self, _point: PointName) {
        let _prev = self.enters.fetch_add(1, Ordering::Relaxed);
    }

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {
        let _prev = self.leaves.fetch_add(1, Ordering::Relaxed);
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Syntax port double that always fails with `WalkError::Library`.
pub(crate) struct FailingSyntax;

impl<I: Instruments> SyntaxOutboundPort<I> for FailingSyntax {
    fn read(
        &self,
        _text: SyntaxSource<'_>,
        _decodings: &mut Decodings,
        _scratch: &mut ParserScratch,
        _builder: &mut FileTreeWriter<'_, I>,
    ) -> Result<(), WalkError> {
        Err(WalkError::Library)
    }
}

/// Builds a walk wired with `FailingSyntax` and a caller-provided `Instruments` spy.
#[must_use = "constructs a walk wired with a failing syntax double and measuring kit"]
pub(crate) fn failing_walk_with<I>(
    instruments: I,
) -> TomlWalk<
    WalkPorts<FailingSyntax, I, impl ryo_language::walk::interface::LanguageServicePort>,
    I,
    impl crate::inbound::use_cases::walk::service::RelationReaders<I>,
>
where
    I: Instruments,
{
    TomlWalk {
        readers: crate::factory::build_readers(instruments.clone()),
        views: FileViewService.opener(instruments.clone()),
        ports: WalkPorts {
            language: crate::domain::language::factory::new(instruments.clone()),
            syntax: FailingSyntax,
            instruments,
        },
    }
}

/// Builds a walk wired with `FailingSyntax` to test `WalkError::Library` propagation.
#[must_use = "constructs a walk wired with a failing syntax double for unit tests"]
pub(crate) fn failing_walk() -> TomlWalk<
    WalkPorts<FailingSyntax, QuietKit, impl ryo_language::walk::interface::LanguageServicePort>,
    QuietKit,
    impl crate::inbound::use_cases::walk::service::RelationReaders<QuietKit>,
> {
    TomlWalk {
        readers: crate::factory::build_readers(QuietKit),
        views: FileViewService.opener(QuietKit),
        ports: WalkPorts {
            language: crate::domain::language::factory::new(QuietKit),
            syntax: FailingSyntax,
            instruments: QuietKit,
        },
    }
}

/// Summary of one relation fill produced by `FillProbe`.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Fixture node numbers by tree storage position.
    pub(crate) preorder: Vec<u32>,
    /// Columns in catalog order, before decoding.
    pub(crate) sink: ColumnSink,
    /// Dictionary containing the symbols written during this fill.
    pub(crate) lookup: ryo_language::FrozenDictionary,
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns written into the sink.
    pub(crate) columns: Count,
    /// Number of rows written into the sink.
    pub(crate) rows: Count,
}

/// Visitor recording a relation fill's `FactAnswer` and row count.
pub(crate) struct DemandVisitor<'a, W, I> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Worker words selected by the fixture.
    words: ryo_language::Dictionary<I>,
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
    ryo_language::ParsedVisitServicePort<W> for DemandVisitor<'_, W, I>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        self.answer =
            Some(facts.fill(self.relation, &self.demand, &mut self.words, &mut self.sink));
    }
}

/// Bind each test walk to a worker tree and dictionary before walking the file.
pub(crate) struct FillProbe<'a, W, I> {
    /// Walk under test.
    walk: &'a W,
    /// Tree storage for the worker.
    tree: ryo_language::FileTree<I>,
    /// Words for the fill.
    words: ryo_language::Dictionary<I>,
}

impl<'a, W: WalkProviderServicePort<Instruments = I>, I: Instruments> FillProbe<'a, W, I> {
    /// Compose a single-file fixture with one selected kit.
    pub(crate) fn new(walk: &'a W, kit: I) -> Self {
        Self {
            walk,
            tree: ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(kit.clone())),
            words: ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(kit),
                &ryo_language::FrozenDictionary::default(),
            ),
        }
    }
    /// Run the walk and collect the selected relation.
    pub(crate) fn fill(
        mut self,
        path: SourcePath<'_>,
        source: SyntaxSource<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        let mut scratch = W::Scratch::default();
        let mut tree = ryo_language::writer(&mut self.tree, W::KIND_COUNT);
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
            source: ByteSlice::from(source.0),
            fields: FieldRequest::Wanted,
        };
        ryo_language::walk::factory::new(self.walk, &mut tree, &mut scratch, &mut visitor)
            .walk(request)?;
        let answer = visitor
            .answer
            .unwrap_or(FactAnswer::Refused(AbsenceCause::NotYetRead));
        Ok(FillSummary {
            answer,
            columns: Count::from(visitor.sink.columns.len()),
            rows: Count::from(visitor.sink.columns.first().map_or(0, Vec::len)),
            preorder: fixture_nodes(&self.tree),
            sink: visitor.sink,
            lookup: ryo_language::freeze(visitor.words),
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

/// The typed references number nodes and tokens together in depth-first source order.
fn fixture_nodes(tree: &ryo_language::FileTree<impl Instruments>) -> Vec<u32> {
    use ryo_language::TreeRead as _;
    let mut preorder = vec![u32::MAX; usize::from(tree.element_count())];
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
        stack.extend(tree.children_of(position).iter().rev().copied());
    }
    preorder
}
