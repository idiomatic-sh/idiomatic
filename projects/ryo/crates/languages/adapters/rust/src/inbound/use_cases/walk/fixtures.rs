//! Test support for the per-file `walk` use case: fake syntax port returning `WalkError::Library`
//! and helper visitor for exercising `WalkUseCase::walk`.

use crate::domain::file_view::types::RustWalk;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource,
    FieldRequest, FileFacts, FileId, FileRelation, FileVisit, Flag, Instruments, MeasurementCount,
    NamedRequest, OutcomeName, PointName, Relation, SourcePath, SourceWords, WalkError,
    WalkRequest,
};
use ryo_language::{FileSources as _, TreeText as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// An application that excludes every source from native processing.
struct DeclineFiles;

impl crate::domain::language::interface::LanguageServicePort for DeclineFiles {
    fn recognizes(&self, _path: SourcePath<'_>) -> ryo_language::Recognition {
        ryo_language::Recognition::Declines
    }
}

/// Keep the production walk's exact collaborators except for the source selection policy.
pub(crate) fn declining_walk() -> impl WalkUseCase {
    selected_walk(DeclineFiles, ryo_language::ExpansionMarksService)
}

/// Keep the rest of the production assembly fixed while replacing one policy.
fn selected_walk<L, M>(
    language: L,
    marks: M,
) -> impl WalkUseCase<Instruments = QuietKit, Scratch = super::use_case::RustScratch>
where
    L: crate::domain::language::interface::LanguageServicePort + Send + Sync + 'static,
    M: ryo_language::ExpansionMarks + Send + Sync + 'static,
{
    let selected = crate::build_walk(QuietKit).ports;
    RustWalk {
        ports: WalkPorts {
            language,
            builders: selected.builders,
            hydration: crate::composition::hydration(QuietKit, marks),
            vocabulary: selected.vocabulary,
            files: selected.files,
            fields: selected.fields,
            mentions: selected.mentions,
            shapes: selected.shapes,
            syntax: selected.syntax,
            notes: selected.notes,
            instruments: selected.instruments,
        },
    }
}

/// Thread-safe `Instruments` spy counting enter/leave pairs for error-path span-balance tests.
#[derive(Clone, Debug, Default)]
pub(crate) struct CountingKit {
    /// Record only this point when a unit case targets one call boundary.
    pub(crate) point: Option<PointName>,
    /// Count of `enter` calls recorded.
    pub(crate) enters: Arc<AtomicUsize>,
    /// Dispatches through `measure_component`, distinct from ordinary spans.
    pub(crate) components: Arc<AtomicUsize>,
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

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure(point, operation)
    }

    fn measure_component<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        if self.point == Some(point) {
            let _previous = self.components.fetch_add(1, Ordering::Relaxed);
        }
        self.measure_with_counts(point, counts, operation)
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
) -> RustWalk<crate::RustWalkPorts<FailingSyntax, impl NotesOutboundPort, I>>
where
    I: Instruments,
{
    let selected = crate::build_walk(instruments).ports;
    RustWalk {
        ports: WalkPorts {
            language: selected.language,
            builders: selected.builders,
            hydration: selected.hydration,
            vocabulary: selected.vocabulary,
            files: selected.files,
            fields: selected.fields,
            mentions: selected.mentions,
            shapes: selected.shapes,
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
pub(crate) fn failing_walk()
-> RustWalk<crate::RustWalkPorts<FailingSyntax, impl NotesOutboundPort, QuietKit>> {
    failing_walk_with(QuietKit)
}

/// Summary of one relation fill produced by `FillProbe`.
#[derive(Clone, Debug)]
pub(crate) struct FillSummary {
    /// Number of elements the parser put into embedded segments.
    pub(crate) embedded: u32,
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns written into the sink.
    pub(crate) columns: Count,
    /// Number of rows written into the sink.
    pub(crate) rows: Count,
}

/// Visitor recording a relation fill's `FactAnswer` and row count.
pub(crate) struct DemandVisitor<I> {
    /// Worker words selected by the fixture.
    words: Dictionary<I>,
    /// Relation to request during the visit.
    pub(crate) relation: Relation,
    /// Demand passed to `facts.fill`.
    pub(crate) demand: Demand,
    /// Observed answer returned by `facts.fill`.
    pub(crate) answer: Option<FactAnswer>,
    /// Number of rows written into the column sink.
    pub(crate) row_count: Count,
    /// Number of columns written into the column sink.
    pub(crate) column_count: Count,
}

impl<I: Instruments> FileVisit for DemandVisitor<I> {
    type Instruments = I;
    fn visit<F>(&mut self, file: FileFacts<'_, I, F>)
    where
        F: FactSource<Instruments = I>,
    {
        let mut sink = ColumnSink::default();
        let answer = file
            .facts
            .fill(self.relation, &self.demand, &mut self.words, &mut sink);
        self.answer = Some(answer);
        self.column_count = Count::from(sink.columns.len());
        self.row_count = Count::from(sink.columns.first().map_or(0, Vec::len));
    }
}

/// Bind each test walk to a worker tree and dictionary before walking the file.
pub(crate) struct FillProbe<'a, W, I> {
    /// Walk under test.
    walk: &'a W,
    /// Recorder shared by the fixture and fact source.
    kit: I,
    /// Tree storage for the worker.
    tree: ryo_language::FileTree<I>,
    /// Words for the fill.
    words: Dictionary<I>,
}

impl<'a, W: WalkUseCase<Instruments = I>, I: Instruments> FillProbe<'a, W, I> {
    /// Compose a single-file fixture with one selected kit.
    pub(crate) fn new(walk: &'a W, kit: I) -> Self {
        Self {
            walk,
            kit: kit.clone(),
            tree: ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(kit.clone())),
            words: ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(kit),
                &ryo_language::FrozenDictionary::default(),
            ),
        }
    }
    /// Run the walk and collect the selected relation.
    pub(crate) fn fill(
        self,
        path: SourcePath<'_>,
        source: SyntaxSource<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        self.fill_into(path, source, relation, demand, &mut W::Scratch::default())
    }

    /// Inspect the file buffers after a real deferred hydration.
    fn fill_into(
        mut self,
        path: SourcePath<'_>,
        source: SyntaxSource<'_>,
        relation: Relation,
        demand: Demand,
        scratch: &mut W::Scratch,
    ) -> Result<FillSummary, WalkError> {
        let mut tree = ryo_language::writer(&mut self.tree, W::KIND_COUNT);
        let mut visitor = DemandVisitor {
            words: self.words,
            relation,
            demand,
            answer: None,
            row_count: Count::from(0_usize),
            column_count: Count::from(0_usize),
        };
        let request = WalkRequest {
            path,
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.0),
            fields: FieldRequest::Wanted,
        };
        self.walk.walk(
            request,
            &mut tree,
            scratch,
            &mut ryo_language::WalkFiles::new(self.walk, &self.kit).bind(&mut visitor),
        )?;
        let answer = visitor
            .answer
            .unwrap_or(FactAnswer::Refused(AbsenceCause::NotYetRead));
        let embedded = self
            .tree
            .embedded_segments()
            .map(|segment| u32::from(segment.end).saturating_sub(u32::from(segment.root)))
            .sum();
        Ok(FillSummary {
            embedded,
            answer,
            columns: visitor.column_count,
            rows: visitor.row_count,
        })
    }
}
/// Visitor probing an unsupported named relation request.
pub(crate) struct UnsupportedNamedVisitor {
    /// Unknown relation descriptor sent to `FactSource::named`.
    pub(crate) unknown: FileRelation,
    /// Whether `WalkError::Unsupported` was returned.
    pub(crate) unsupported: Flag,
}

impl FileVisit for UnsupportedNamedVisitor {
    type Instruments = QuietKit;
    fn visit<F>(&mut self, file: FileFacts<'_, QuietKit, F>)
    where
        F: FactSource<Instruments = QuietKit>,
    {
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let results = file.facts.named(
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

use super::readers::source_location::composition::SourceLocationItem;
use super::service::RustRelations;
use crate::domain::file_view::interface::{FileCell, FileView as _, ReadFile};
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::model::types::ReadIndexes;
use crate::domain::relations::collections::relations::annotates::item::AnnotatesItem;
use crate::domain::relations::collections::relations::assigns::item::AssignsItem;
use crate::domain::relations::collections::relations::attribute_path::item::AttributePathItem;
use crate::domain::relations::collections::relations::call_argument::item::CallArgumentItem;
use crate::domain::relations::collections::relations::decorates::item::DecoratesItem;
use crate::domain::relations::collections::relations::defines::item::DefinesItem;
use crate::domain::relations::collections::relations::function::item::FunctionItem;
use crate::domain::relations::collections::relations::inherits::item::InheritsItem;
use crate::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem;
use crate::domain::relations::collections::relations::parameter::item::ParameterItem;
use crate::domain::relations::collections::relations::reference::item::ReferenceItem;
use crate::domain::relations::collections::relations::resolves::item::ResolvesItem;
use crate::domain::relations::collections::relations::scope::item::ScopeItem;
use crate::domain::relations::collections::relations::static_call::item::StaticCallItem;
use crate::domain::relations::collections::relations::static_import::item::StaticImportItem;
use crate::domain::relations::collections::relations::string_literal::item::StringLiteralItem;
use crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem;
use crate::domain::relations::collections::relations::visibility::item::VisibilityItem;
use crate::fixtures::contract::Collect;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::{ByteSpan, Diagnostic, Dictionary, Elements, KindBits, Position, Symbols};

/// Records visits and conversions independently of the dispatcher's instrumentation.
#[derive(Clone)]
struct TracedReader<'a> {
    /// Production file reader.
    reader: crate::RustReader<QuietKit, ryo_language::ElementReadsService>,
    /// Calls to the selected traversal.
    visits: &'a AtomicUsize,
    /// Calls to the selected cell conversion.
    conversions: &'a AtomicUsize,
    /// Source locations read from the selected view.
    spans: &'a AtomicUsize,
    /// Diagnostic traversals on the selected view.
    diagnostics: &'a AtomicUsize,
}

impl ReadFile for TracedReader<'_> {
    fn syntax(&self) -> &impl crate::domain::rust_syntax::interface::RustSyntax {
        self.reader.syntax()
    }
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a> {
        self.reader.split(file)
    }

    fn element_kind(&self, elements: &Elements, at: Position) -> KindBits {
        self.reader.element_kind(elements, at)
    }

    fn element_span(&self, elements: &Elements, at: Position) -> ByteSpan {
        let _previous = self.spans.fetch_add(1, Ordering::Relaxed);
        self.reader.element_span(elements, at)
    }

    fn file_diagnostics<'e>(
        &self,
        elements: &'e Elements,
    ) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        let _previous = self.diagnostics.fetch_add(1, Ordering::Relaxed);
        self.reader.file_diagnostics(elements)
    }

    fn child_positions<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'e {
        self.reader.child_positions(elements, at)
    }

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        let _previous = self.visits.fetch_add(1, Ordering::Relaxed);
        self.reader.visited(elements, scope)
    }

    fn cell<T>(
        &self,
        value: T,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl Instruments>,
    ) -> T
    where
        T: FileCell,
    {
        let _previous = self.conversions.fetch_add(1, Ordering::Relaxed);
        self.reader.cell(value, symbols, source, words)
    }
}

/// Verify that the declaration writer resolves vocabulary through its selected reader.
#[derive(Clone)]
struct TracedRefinements<'a>(&'a AtomicUsize);

impl crate::domain::refinements::interface::Refinements for TracedRefinements<'_> {
    fn refinement_name(
        &self,
        declared: crate::domain::refinements::types::Declared,
    ) -> ryo_language::NameText<'static> {
        assert_eq!(
            declared,
            crate::domain::refinements::types::Declared::Function
        );
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        ryo_language::NameText::from("selected function")
    }
}

/// Require the same complete set of relation implementations as the production walk.
fn traced_worker<'a>(
    reader: TracedReader<'a>,
    lookups: &'a AtomicUsize,
) -> impl RustRelations + 'a {
    crate::build_files(reader, QuietKit, TracedRefinements(lookups))
}

/// Exercise the selected relation reader on a scripted file.
pub(super) fn traced_relations(source: &str) -> Option<(usize, usize)> {
    let visits = AtomicUsize::new(0);
    let conversions = AtomicUsize::new(0);
    let spans = AtomicUsize::new(0);
    let diagnostics = AtomicUsize::new(0);
    let lookups = AtomicUsize::new(0);
    let worker = traced_worker(
        TracedReader {
            reader: crate::rust_reader(ryo_language::ElementReadsService, QuietKit),
            visits: &visits,
            conversions: &conversions,
            spans: &spans,
            diagnostics: &diagnostics,
        },
        &lookups,
    );
    let piece = tree_of(source)?;
    let (mut elements, mut symbols, text) = table_of(&piece);
    let positions = crate::rust_reader(ryo_language::ElementReadsService, QuietKit)
        .visited(&elements, VisitScope::WithExpansions)
        .count();
    let mut file = RustFile {
        shapes: &crate::rust_shapes(ryo_language::ElementReadsService, QuietKit),
        elements: &mut elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &ryo_language::FrozenDictionary::default(),
    );
    let mut rows = Collect::default();
    worker.fill_relation::<FunctionItem>(&mut file, &mut words, &mut rows);
    let functions = rows
        .by_relation
        .get(&Relation::Function)
        .map_or(0, Vec::len);
    assert_eq!(visits.load(Ordering::Relaxed), 1);
    assert_eq!(conversions.load(Ordering::Relaxed), 1);

    // Every specialized writer must use the selected reader, even for an empty result.
    macro_rules! verify_traversal {
        ($item:ty) => {
            let before = visits.load(Ordering::Relaxed);
            worker.fill_relation::<$item>(&mut file, &mut words, &mut rows);
            assert_eq!(
                visits.load(Ordering::Relaxed),
                before + 1,
                concat!(stringify!($item), " must traverse the selected reader")
            );
        };
    }
    verify_traversal!(AttributePathItem);
    verify_traversal!(StaticImportItem);
    verify_traversal!(ResolvesItem);
    verify_traversal!(StringLiteralItem);
    verify_traversal!(VisibilityItem);

    verify_traversal!(DefinesItem);
    assert_eq!(
        lookups.load(Ordering::Relaxed),
        1,
        "selected declaration vocabulary"
    );
    assert_eq!(
        rows.by_relation.get(&Relation::Defines).map(Vec::len),
        Some(1)
    );
    verify_traversal!(ScopeItem);
    verify_traversal!(ReferenceItem);
    verify_traversal!(ParameterItem);
    verify_traversal!(NumericLiteralItem);
    verify_traversal!(AnnotatesItem);
    verify_traversal!(AssignsItem);
    verify_traversal!(InheritsItem);
    verify_traversal!(StaticCallItem);
    verify_traversal!(CallArgumentItem);
    verify_traversal!(DecoratesItem);
    worker.fill_relation::<SourceLocationItem>(&mut file, &mut words, &mut rows);
    assert_eq!(
        rows.by_relation
            .get(&Relation::SourceLocation)
            .map(Vec::len),
        Some(positions)
    );
    assert_eq!(spans.load(Ordering::Relaxed), positions);

    worker.fill_relation::<SyntaxErrorItem>(&mut file, &mut words, &mut rows);
    assert!(!rows.by_relation.contains_key(&Relation::SyntaxError));
    Some((functions, diagnostics.load(Ordering::Relaxed)))
}

/// The unmeasured element writer must never adopt or release a segment.
struct CountMarks(Arc<AtomicUsize>);
impl ryo_language::ExpansionMarks for CountMarks {
    fn adopt(&self, _: &mut ryo_language::TableBuilder<'_>, _: Position) {
        panic!("adoption belongs to the measured worker")
    }
    fn mark_expansion(
        &self,
        builder: &mut ryo_language::TableBuilder<'_>,
        element: Position,
        call_site: Position,
        expansion: ryo_language::ExpansionId,
    ) {
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        ryo_language::ExpansionMarksService.mark_expansion(builder, element, call_site, expansion);
    }
    fn release(&self, _: &mut ryo_language::TableBuilder<'_>) {
        panic!("release belongs to the measured worker")
    }
}

/// Account for every replayed position, then recycle the complete worker scratch.
pub(super) fn verify_replay_reset() -> Result<(), WalkError> {
    let marked = Arc::new(AtomicUsize::new(0));
    let walk = selected_walk(
        crate::domain::language::service::LanguageService::new(QuietKit),
        CountMarks(Arc::clone(&marked)),
    );
    let mut scratch = super::use_case::RustScratch::default();
    let summary = FillProbe::new(&walk, QuietKit).fill_into(
        SourcePath::from("sample.rs"),
        SyntaxSource(b"fn f() { m!(x + 1); n!(x); }"),
        Relation::SourceLocation,
        Demand::Exists,
        &mut scratch,
    )?;
    assert!(summary.embedded > 1);
    assert_eq!(
        u32::try_from(marked.load(Ordering::Relaxed)),
        Ok(summary.embedded)
    );
    assert_ne!(scratch.model.line_starts.len(), 0);
    assert_ne!(scratch.token_bits.len(), 0);
    scratch.scratch_text.0.push_str("remaining bytes");
    scratch.scratch_text.0.reserve(65_536);
    walk.reset_after_file(&mut scratch);
    assert_eq!(scratch.model.line_starts.len(), 0);
    assert_eq!(scratch.token_bits.len(), 0);
    assert_eq!(scratch.scratch_text.0.len(), 0);
    assert!(scratch.scratch_text.0.capacity() <= 32 * 1024);
    Ok(())
}
