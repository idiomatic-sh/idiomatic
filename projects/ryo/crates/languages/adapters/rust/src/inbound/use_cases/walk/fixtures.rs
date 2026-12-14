//! Test support for the per-file `walk` use case: fake syntax port returning `WalkError::Library`
//! and helper visitor for exercising `WalkUseCase::walk`.

use crate::domain::file_view::types::RustWalk;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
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
    crate::factory::build_worker(
        QuietKit,
        DeclineFiles,
        crate::factory::file_view(QuietKit, ryo_language::ElementReadsService),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::service::ScopesService,
    )
}

/// Thread-safe `Instruments` spy counting enter/leave pairs for error-path span-balance tests.
#[derive(Clone, Debug, Default)]
pub(crate) struct CountingKit {
    /// Record only this point when a unit case targets one call boundary.
    pub(crate) point: Option<PointName>,
    /// Count of `enter` calls recorded.
    pub(crate) enters: Arc<AtomicUsize>,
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

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if self.point.is_none_or(|selected| selected == start) {
            let _prev = self.leaves.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Builds a walk wired with `FailingSyntax` and a caller-provided `Instruments` spy.
#[must_use = "constructs a walk wired with a failing syntax double and measuring kit"]
pub(crate) fn failing_walk_with<I>(
    instruments: I,
) -> RustWalk<
    crate::factory::RustWalkPorts<
        FailingSyntax,
        impl NotesPort,
        I,
        impl ryo_language::walk::interface::LanguageServicePort,
        impl crate::domain::file_view::interface::FileViewServicePort + Send + Sync,
        impl crate::domain::mention::interface::MentionServicePort + Send + Sync,
        impl crate::domain::file_view::interface::RelationReadersServicePort<I> + Send + Sync,
    >,
>
where
    I: Instruments,
{
    let selected = crate::factory::build_worker(
        instruments.clone(),
        crate::domain::language::factory::new(instruments.clone()),
        crate::factory::file_view(instruments, ryo_language::ElementReadsService),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::service::ScopesService,
    )
    .ports;
    RustWalk {
        ports: WalkPorts {
            language: selected.language,
            builders: selected.builders,
            expansion_marks: selected.expansion_marks,
            roles: selected.roles,
            files: selected.files,
            model: selected.model,
            fields: selected.fields,
            mentions: selected.mentions,
            readers: selected.readers,
            syntax: FailingSyntax,
            notes: selected.notes,
            instruments: selected.instruments,
        },
    }
}

/// Syntax port double that always fails with `WalkError::Library`.
pub(crate) struct FailingSyntax;

impl SyntaxOutboundPort for FailingSyntax {
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn read(&self, _text: SyntaxSource<'_>, _out: &mut impl Output) -> Result<(), WalkError> {
        Err(WalkError::Library)
    }
}

/// Builds a walk wired with `FailingSyntax` to test `WalkError::Library` propagation.
#[must_use = "constructs a walk wired with a failing syntax double for unit tests"]
pub(crate) fn failing_walk() -> RustWalk<
    crate::factory::RustWalkPorts<
        FailingSyntax,
        impl NotesPort,
        QuietKit,
        impl ryo_language::walk::interface::LanguageServicePort,
        impl crate::domain::file_view::interface::FileViewServicePort + Send + Sync,
        impl crate::domain::mention::interface::MentionServicePort + Send + Sync,
        impl crate::domain::file_view::interface::RelationReadersServicePort<QuietKit> + Send + Sync,
    >,
> {
    failing_walk_with(QuietKit)
}

/// Summary of one relation fill produced by `FillProbe`.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// The actual written cells and the dictionary that resolves their symbols.
    pub(crate) sink: ColumnSink,
    /// Frozen worker words after the relation has filled its columns.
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
    /// Keep the written columns for the typed fixture assertions.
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
        assert!(self.answer.is_none(), "one visit per file");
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
