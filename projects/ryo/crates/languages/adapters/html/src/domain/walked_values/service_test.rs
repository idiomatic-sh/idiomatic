//! Exercise the HTML row writers through their contract and through the linked worker.

use super::interface::WalkedValuesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::FileViewReadServicePort;
use crate::domain::file_view::{
    self,
    interface::FileViewServicePort,
    types::{HtmlFile, HtmlScratch},
};
use crate::domain::syntax::types::{Kind, Property};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::syntax;
use crate::outbound::syntax::fixtures::contract::read;
use ryo_language::{
    ByteSlice, Count, FieldRequest, FileId, FrozenDictionary, Missing, ReportText, Rows,
    SourcePath, Symbol, TextId, WalkRequest,
};
use ryo_language::{ByteSpan, Dictionary, FileColumns, Instruments, NameText, NodeId, Position};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let writer = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    let request = WalkRequest {
        path: SourcePath::from("doc.html"),
        file: FileId::from(7_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
    };
    read(&syntax(), writer, &request).expect("HTML syntax");
    let mut scratch = HtmlScratch::default();
    let view = file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
        ryo_language::CellsService,
        ryo_language::Cells::node_id,
    );
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
        .open(ryo_language::TreeRead::finished(writer).as_ref(), &request);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut definitions = Captured(Vec::new());
    let mut runs = Captured(Vec::new());
    let mut references = Captured(Vec::new());
    let mut scopes = Captured(Vec::new());
    let defines_calls = (1, 4, 4);
    assert_ne!(probe.take(), defines_calls);
    service.defines_rows(&mut file, &mut words, &mut definitions);
    assert_eq!(probe.take(), defines_calls);
    let prose_calls = (1, 4, 2);
    assert_ne!(probe.take(), prose_calls);
    service.prose_rows(&mut file, &mut words, &mut runs);
    assert_eq!(probe.take(), prose_calls);
    let references_calls = (1, 2, 1);
    assert_ne!(probe.take(), references_calls);
    service.reference_rows(&file, &mut words, &mut references);
    assert_eq!(probe.take(), references_calls);
    let scopes_calls = (1, 4, 0);
    assert_ne!(probe.take(), scopes_calls);
    service.scope_rows(&file, &mut scopes);
    assert_eq!(probe.take(), scopes_calls);
    let frozen = &words;
    let text = |symbol: Symbol| {
        <&[u8]>::from(ryo_language::TextBytes::from(
            &frozen[TextId::from(u32::from(symbol))],
        ))
    };
    let [section, label] = definitions.0.as_slice() else {
        panic!("expected a section and its id");
    };
    assert_eq!(text(section.name), b"Hello world");
    assert_eq!(text(label.name), b"s");
    let [heading, paragraph] = runs.0.as_slice() else {
        panic!("expected two prose runs");
    };
    assert_eq!(text(heading.text), b"Hello world");
    assert_eq!(text(paragraph.text), b"Read now.");
    assert_eq!(paragraph.owner, section.id);
    let [link] = references.0.as_slice() else {
        panic!("expected one link");
    };
    assert_eq!(text(link.target), b"a.html");
    assert_eq!(link.owner, section.id);
    let [root, nested] = scopes.0.as_slice() else {
        panic!("expected root and section scopes");
    };
    assert_eq!(nested.parent, root.child);
    assert_eq!(nested.child, section.id);
    assert_eq!(nested.file, request.file);
}

fn subject(input: Input) -> Value {
    let reader = crate::fixtures::reading::new(QuietKit, QuietKit);
    usize::from(
        reader
            .read_at::<ryo_language::Scope>("doc.html", input)
            .rows,
    )
}

#[test]
fn succeeds() {
    let probe = ViewProbe::default();
    let view = file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
        ryo_language::CellsService,
        ryo_language::Cells::node_id,
    );
    check(
        &super::factory::new(QuietKit, ObservedView::new(view, &probe)),
        &probe,
    );
    worker_measures_each_writer();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// The three direct readers must use the selected view for every node and word.
#[test]
fn direct_readers_use_the_injected_view() {
    use crate::inbound::use_cases::walk::readers::fills::interface::RelationReadersServicePort as _;
    use ryo_language::FillItem as _;

    let source = b"<!-- hello --><a href=\"help.html\">ok</a>";
    let request = WalkRequest {
        path: SourcePath::from("doc.html"),
        file: FileId::from(7_u32),
        source: ByteSlice::from(source.as_slice()),
        fields: FieldRequest::Wanted,
    };
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let writer = ryo_language::TreeRead::writer(&mut tree, Count::from(32_usize));
    read(&syntax(), writer, &request).expect("HTML syntax");
    let mut scratch = HtmlScratch::default();
    let probe = ViewProbe::default();
    let marker = NodeId::from(901_u64);
    let view = file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
        marker,
        |value, _, _| *value,
    );
    let readers = crate::factory::build_readers(
        QuietKit,
        ryo_language::DiagnosticRowsService::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
        ObservedView::new(view.clone(), &probe),
    );
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
        .open(ryo_language::TreeRead::finished(writer).as_ref(), &request);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut comments = Captured(Vec::new());
    readers.comment().fill(&mut file, &mut words, &mut comments);
    assert_eq!(probe.take(), (1, 1, 1));
    let [comment] = comments.0.as_slice() else {
        panic!("expected a comment")
    };
    assert_eq!(comment.id, marker);
    let mut literals = Captured(Vec::new());
    readers
        .string_literal()
        .fill(&mut file, &mut words, &mut literals);
    assert_eq!(probe.take(), (1, 2, 1));
    let [literal] = literals.0.as_slice() else {
        panic!("expected one attribute")
    };
    assert_eq!((literal.occurrence, literal.owner), (marker, marker));
    let mut locations = Captured(Vec::new());
    readers
        .source_location()
        .fill(&mut file, &mut words, &mut locations);
    // Synthetic elements can have no source span. Every emitted location needs one id.
    assert!(locations.0.iter().any(|row| row.span == comment.span));
    assert!(locations.0.iter().any(|row| row.span == literal.span));
    assert_eq!(probe.take(), (1, locations.0.len(), 0));
    assert!(locations.0.iter().all(|row| row.id == marker));
}

fn worker_measures_each_writer() {
    use crate::domain::relations::collections::relations::fixtures::contract::{
        Source, check_with,
    };
    use ryo_language::RelationsItem as _;
    macro_rules! measured {
        ($relation:ident, $name:literal, $method:literal) => {{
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
            let count = check_with(fixture, ryo_language::$relation::kinds(), |path, source| {
                point
                    .verify_once(|| reader.read_at::<ryo_language::$relation>(path, source))
                    .expect("one measured writer on the selected worker")
            });
            assert!(count > 0);
        }};
    }
    measured!(Defines, "defines", "defines_rows");
    measured!(Prose, "prose", "prose_rows");
    measured!(Reference, "reference", "reference_rows");
    measured!(Scope, "scope", "scope_rows");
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
