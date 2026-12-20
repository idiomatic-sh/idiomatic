//! Exercise the HTML row writers through their contract and through the linked worker.
use super::interface::WalkedValuesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view;
use crate::domain::file_view::interface::{FileViewReadServicePort, FileViewServicePort};
use crate::domain::file_view::types::{HtmlFile, HtmlScratch};
use crate::domain::relations::collections::relations::fixtures::contract::{Source, check_with};
use crate::domain::syntax::types::{Kind, Property};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::inbound::use_cases::walk::readers::fills::interface::RelationReadersServicePort as _;
use crate::outbound::syntax::fixtures::contract;
use ryo_language::ByteSpan;
use ryo_language::CatalogMembership;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Count;
use ryo_language::DeclarationKind;
use ryo_language::DefinesRow;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::ProseRow;
use ryo_language::ReferenceRow;
use ryo_language::RelationsItem;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::Scope;
use ryo_language::ScopeRow;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::concepts::fill_item::interface::FillItemServicePort as _;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Complete rows from a valid HTML file.
struct Captured<R>(Vec<R>);

impl<R> Rows<R> for Captured<R> {
    fn write(&mut self, row: R) {
        self.0.push(row);
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        panic!("unexpected partial rows: {report:?} {missing:?}");
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        panic!("unexpected partial rows at {file:?}: {report:?} {missing:?}");
    }
}

const SAMPLE: &[u8] = b"<section id=\"s\"><h1>Hello  <span>world</span></h1><p>Read <code>x</code> <a href=\"a.html\">now</a>.</p></section>";

type Input = &'static [u8];
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("root_and_named_section_define_two_scopes"),
    word: Word::Succeeds,
    input: || SAMPLE,
    expect: Expect::Value(2),
}];

/// Verify the four writers share the same node identities, dictionary and section owner.
fn check(service: &impl WalkedValuesServicePort<QuietKit>, probe: &ViewProbe) {
    let source = SAMPLE;
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = TreeRead::writer(&mut tree, Count::from(64_usize));
    let request = WalkRequest {
        path: SourcePath::from("doc.html"),
        file: FileId::from(7_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    contract::read(&contracts::syntax(), writer, &request).expect("HTML syntax");
    let mut scratch = HtmlScratch::default();
    let view = file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        ryo_provider_fixtures::cells(QuietKit),
        Cells::node_id,
    );
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
        .open(TreeRead::finished(writer).as_ref(), &request);
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let defines_calls = (1, 4, 4);
    assert_ne!(probe.take(), defines_calls);
    let definitions = service
        .defines_rows(&mut file, &mut words)
        .collect::<Vec<_>>();
    assert_eq!(probe.take(), defines_calls);
    let prose_calls = (1, 4, 2);
    assert_ne!(probe.take(), prose_calls);
    let runs = service
        .prose_rows(&mut file, &mut words)
        .collect::<Vec<_>>();
    assert_eq!(probe.take(), prose_calls);
    let references_calls = (1, 2, 1);
    assert_ne!(probe.take(), references_calls);
    let references = service
        .reference_rows(&file, &mut words)
        .collect::<Vec<_>>();
    assert_eq!(probe.take(), references_calls);
    let scopes_calls = (1, 4, 0);
    assert_ne!(probe.take(), scopes_calls);
    let scopes = service.scope_rows(&file).collect::<Vec<_>>();
    assert_eq!(probe.take(), scopes_calls);
    check_values(
        &words,
        &definitions,
        &runs,
        &references,
        &scopes,
        request.file,
    );
    let expected_definitions = expected_definitions();
    let expected_prose = expected_prose();
    let expected_references = expected_references();
    let expected_scopes = expected_scopes();
    assert_eq!(
        service
            .defines_rows(&mut file, &mut words)
            .collect::<Vec<_>>(),
        expected_definitions
    );
    assert_eq!(
        service
            .prose_rows(&mut file, &mut words)
            .collect::<Vec<_>>(),
        expected_prose
    );
    assert_eq!(
        service
            .reference_rows(&file, &mut words)
            .collect::<Vec<_>>(),
        expected_references
    );
    assert_eq!(
        service.scope_rows(&file).collect::<Vec<_>>(),
        expected_scopes
    );
    assert_eq!(probe.take(), (4, 14, 7));
}

/// Check the first read by spelling before the dictionary is reused.
fn check_values(
    frozen: &Dictionary,
    definitions: &[DefinesRow],
    runs: &[ProseRow],
    references: &[ReferenceRow],
    scopes: &[ScopeRow],
    file: FileId,
) {
    let text =
        |symbol: Symbol| <&[u8]>::from(TextBytes::from(&frozen[TextId::from(u32::from(symbol))]));
    let [section, label] = definitions else {
        panic!("expected a section and its id");
    };
    assert_eq!(text(section.name), b"Hello world");
    assert_eq!(text(label.name), b"s");
    let [heading, paragraph] = runs else {
        panic!("expected two prose runs");
    };
    assert_eq!(text(heading.text), b"Hello world");
    assert_eq!(text(paragraph.text), b"Read now.");
    assert_eq!(paragraph.owner, section.id);
    let [link] = references else {
        panic!("expected one link");
    };
    assert_eq!(text(link.target), b"a.html");
    assert_eq!(link.owner, section.id);
    let [root, nested] = scopes else {
        panic!("expected root and section scopes");
    };
    assert_eq!(nested.parent, root.child);
    assert_eq!(nested.child, section.id);
    assert_eq!(nested.file, file);
}

/// File 7 with the element ordinal in the low half of its identity.
fn node(ordinal: u32) -> NodeId {
    NodeId::from((7_u64 << 32) | u64::from(ordinal))
}
fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}
fn expected_definitions() -> [DefinesRow; 2] {
    let file = FileId::from(7_u32);
    [
        DefinesRow {
            id: node(5),
            kind: DeclarationKind::Section,
            refinement: Symbol::from(1_u32),
            name: Symbol::from(0_u32),
            owner: node(0),
            file,
            span: span(0, 112),
        },
        DefinesRow {
            id: node(6),
            kind: DeclarationKind::Label,
            refinement: Symbol::from(3_u32),
            name: Symbol::from(2_u32),
            owner: node(5),
            file,
            span: span(9, 15),
        },
    ]
}
fn expected_prose() -> [ProseRow; 2] {
    let file = FileId::from(7_u32);
    [
        ProseRow {
            id: node(7),
            owner: node(5),
            text: Symbol::from(0_u32),
            file,
            span: span(16, 50),
        },
        ProseRow {
            id: node(11),
            owner: node(5),
            text: Symbol::from(4_u32),
            file,
            span: span(50, 102),
        },
    ]
}
fn expected_references() -> [ReferenceRow; 1] {
    [ReferenceRow {
        occurrence: node(17),
        owner: node(5),
        target: Symbol::from(5_u32),
        file: FileId::from(7_u32),
        span: span(76, 89),
    }]
}
fn expected_scopes() -> [ScopeRow; 2] {
    let file = FileId::from(7_u32);
    [
        ScopeRow {
            parent: node(0),
            child: node(0),
            file,
            span: span(0, 112),
        },
        ScopeRow {
            parent: node(0),
            child: node(5),
            file,
            span: span(0, 112),
        },
    ]
}

fn subject(input: Input) -> Value {
    let reader = crate::fixtures::reading::new(QuietKit, QuietKit);
    usize::from(reader.read_at::<Scope>("doc.html", input).rows)
}

#[test]
fn succeeds() {
    let probe = ViewProbe::default();
    let view = file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        ryo_provider_fixtures::cells(QuietKit),
        Cells::node_id,
    );
    check(
        &super::factory::new(QuietKit, ObservedView::new(view, &probe)),
        &probe,
    );
    direct_readers_use_the_injected_view();
    worker_measures_each_writer();
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// The three direct readers must use the selected view for every node and word.
fn direct_readers_use_the_injected_view() {
    let source = b"<!-- hello --><a href=\"help.html\">ok</a>";
    let request = WalkRequest {
        path: SourcePath::from("doc.html"),
        file: FileId::from(7_u32),
        source: ByteSlice::from(source.as_slice()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = TreeRead::writer(&mut tree, Count::from(32_usize));
    contract::read(&contracts::syntax(), writer, &request).expect("HTML syntax");
    let mut scratch = HtmlScratch::default();
    let probe = ViewProbe::default();
    let marker = NodeId::from(901_u64);
    let view = file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        marker,
        |value, _, _| *value,
    );
    let readers = crate::factory::build_readers(
        QuietKit,
        ryo_language::author::concepts::diagnostics::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
        ObservedView::new(view.clone(), &probe),
    );
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
        .open(TreeRead::finished(writer).as_ref(), &request);
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut comments = Captured(Vec::new());
    bind(readers.comment(), &mut comments).fill(&mut file, &mut words);
    assert_eq!(probe.take(), (1, 1, 1));
    let [comment] = comments.0.as_slice() else {
        panic!("expected a comment")
    };
    assert_eq!(comment.id, marker);
    let mut literals = Captured(Vec::new());
    bind(readers.string_literal(), &mut literals).fill(&mut file, &mut words);
    assert_eq!(probe.take(), (1, 2, 1));
    let [literal] = literals.0.as_slice() else {
        panic!("expected one attribute")
    };
    assert_eq!((literal.occurrence, literal.owner), (marker, marker));
    let mut locations = Captured(Vec::new());
    bind(readers.source_location(), &mut locations).fill(&mut file, &mut words);
    // Synthetic elements can have no source span. Every emitted location needs one id.
    assert!(locations.0.iter().any(|row| row.span == comment.span));
    assert!(locations.0.iter().any(|row| row.span == literal.span));
    assert_eq!(probe.take(), (1, locations.0.len(), 0));
    assert!(locations.0.iter().all(|row| row.id == marker));
}

fn bind<'a, B, R>(
    binding: &'a B,
    sink: &'a mut Captured<R::Row>,
) -> B::Reader<'a, Captured<R::Row>, ()>
where
    B: FillBindingServicePort<Relation = R>,
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    B::Reader::from((binding, sink, ()))
}
fn worker_measures_each_writer() {
    macro_rules! measured {
        ($relation:ident, $name:literal, $method:literal,$pulls:literal) => {{
            let point = ryo_replay::PointProbe::new(concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::walked_values::service::WalkedValuesService.",
                $method
            ));
            let reader = crate::fixtures::reading::new(point.worker(), point.storage());
            let fixture = Source::fixture(
                concat!($name, "/input.html"),
                include_bytes!(concat!(
                    "../../../tests/fixtures/relations/",
                    $name,
                    "/input.html"
                )),
            );
            let count = check_with(
                fixture,
                ryo_provider_fixtures::catalog(QuietKit).kinds(ryo_language::$relation::RELATION),
                |path, source| {
                    point
                        .verify_calls($pulls, || {
                            reader.read_at::<ryo_language::$relation>(path, source)
                        })
                        .expect("each yielded row and the terminal pull on the worker")
                },
            );
            assert_eq!(count + 1, $pulls);
        }};
    }
    measured!(Defines, "defines", "defines_rows", 4);
    measured!(Prose, "prose", "prose_rows", 4);
    measured!(Reference, "reference", "reference_rows", 8);
    measured!(Scope, "scope", "scope_rows", 3);
}

/// Per-writer activity recorded by the injected view.
#[derive(Clone, Default)]
struct ViewProbe {
    traversals: Arc<AtomicUsize>,
    nodes: Arc<AtomicUsize>,
    words: Arc<AtomicUsize>,
}

impl ViewProbe {
    /// Clear the counters so each writer has an independent expectation.
    fn take(&self) -> (usize, usize, usize) {
        (
            self.traversals.swap(0, Ordering::Relaxed),
            self.nodes.swap(0, Ordering::Relaxed),
            self.words.swap(0, Ordering::Relaxed),
        )
    }
}

/// Observe traversals without changing the tree, dictionary or emitted rows.
#[derive(Clone)]
struct ObservedView<V> {
    inner: V,
    probe: ViewProbe,
}

impl<V> ObservedView<V> {
    fn new(inner: V, probe: &ViewProbe) -> Self {
        Self {
            inner,
            probe: probe.clone(),
        }
    }
}

impl<I: Instruments, V: FileViewServicePort<I>> FileViewServicePort<I> for ObservedView<V> {
    type Reader<'worker, 'f>
        = ObservedReader<'worker, 'f, Self>
    where
        Self: 'worker;

    fn kind(&self, tree: &FileColumns, at: Position) -> Kind {
        self.inner.kind(tree, at)
    }
    fn children<'t>(
        &self,
        tree: &'t FileColumns,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, I, V> {
        self.inner.children(tree, at)
    }
    fn parent(&self, tree: &FileColumns, at: Position) -> Position {
        self.inner.parent(tree, at)
    }
    fn elements(&self, tree: &FileColumns) -> impl Iterator<Item = Position> {
        let _previous = self.probe.traversals.fetch_add(1, Ordering::Relaxed);
        self.inner.elements(tree)
    }
    fn property<'t>(
        &self,
        tree: &'t FileColumns,
        at: Position,
        property: Property,
    ) -> NameText<'t> {
        self.inner.property(tree, at, property)
    }
    fn target<'t>(&self, tree: &'t FileColumns, at: Position) -> NameText<'t> {
        self.inner.target(tree, at)
    }
    fn span_at(&self, tree: &FileColumns, at: Position) -> ByteSpan {
        self.inner.span_at(tree, at)
    }
    fn node_cell(&self, file: FileId, at: Position) -> NodeId {
        let _previous = self.probe.nodes.fetch_add(1, Ordering::Relaxed);
        self.inner.node_cell(file, at)
    }
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let _previous = self.probe.words.fetch_add(1, Ordering::Relaxed);
        self.inner.word(words, text)
    }
}

/// Opens a file through the observed worker.
struct ObservedReader<'worker, 'f, W> {
    /// Instrumented test worker.
    worker: &'worker W,
    /// Reusable file storage.
    scratch: &'f mut HtmlScratch,
}

impl<'worker, 'f, W> From<(&'worker W, &'f mut HtmlScratch)> for ObservedReader<'worker, 'f, W> {
    fn from((worker, scratch): (&'worker W, &'f mut HtmlScratch)) -> Self {
        Self { worker, scratch }
    }
}

impl<'f, I: Instruments, V> FileViewReadServicePort<'f, I>
    for ObservedReader<'_, 'f, ObservedView<V>>
where
    V: FileViewServicePort<I>,
{
    fn open(self, tree: &'f FileColumns, request: &WalkRequest<'f>) -> HtmlFile<'f> {
        V::Reader::from((&self.worker.inner, self.scratch)).open(tree, request)
    }
}
