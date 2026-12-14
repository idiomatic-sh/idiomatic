//! Exercise the HTML row writers through their contract and through the linked worker.

use super::interface::WalkedValuesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::{
    self,
    interface::FileViewServicePort,
    types::{HtmlFile, HtmlScratch},
};
use crate::domain::syntax::types::{Kind, Property};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::syntax;
use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{
    ByteSlice, Count, FieldRequest, FileId, FrozenDictionary, Lookup as _, Missing, ReportText,
    Rows, SourcePath, Symbol, TextId, WalkRequest,
};
use ryo_language::{ByteSpan, Dictionary, FileTree, Instruments, NameText, NodeId, Position};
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

type Input = &'static [u8];
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("extracts_section_title_prose_and_reference"),
    word: Word::Succeeds,
    input: || {
        b"<section id=\"s\"><h1>Hello  <span>world</span></h1><p>Read <code>x</code> <a href=\"a.html\">now</a>.</p></section>"
    },
    expect: Expect::Value(2),
}];

/// Verify the four writers share the same node identities, dictionary and section owner.
fn check(values: &impl WalkedValuesServicePort, source: Input) -> Value {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut writer = ryo_language::writer(&mut tree, Count::from(64_usize));
    let request = WalkRequest {
        path: SourcePath::from("doc.html"),
        file: FileId::from(7_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
    };
    syntax()
        .read(SyntaxSource(source), request.path, &mut writer)
        .expect("HTML syntax");
    let mut scratch = HtmlScratch::default();
    let view = file_view::factory::new(QuietKit, ryo_language::CellsService);
    let mut file = view.open(&mut writer, &request, &mut scratch);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut definitions = Captured(Vec::new());
    let mut prose = Captured(Vec::new());
    let mut references = Captured(Vec::new());
    let mut scopes = Captured(Vec::new());
    values.defines_rows(&mut file, &mut words, &mut definitions);
    values.prose_rows(&mut file, &mut words, &mut prose);
    values.reference_rows(&file, &mut words, &mut references);
    values.scope_rows(&file, &mut scopes);
    let frozen = ryo_language::share(&words);
    let text = |symbol: Symbol| <&[u8]>::from(frozen.text(TextId::from(u32::from(symbol))));
    let [section, label] = definitions.0.as_slice() else {
        panic!("expected a section and its id");
    };
    assert_eq!(text(section.name), b"Hello world");
    assert_eq!(text(label.name), b"s");
    let [heading, paragraph] = prose.0.as_slice() else {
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
    scopes.0.len()
}

fn subject(input: Input) -> Value {
    let view = file_view::factory::new(QuietKit, ryo_language::CellsService);
    check(&super::factory::new(QuietKit, view), input)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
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

/// Observe traversals without changing the tree, dictionary or emitted rows.
#[derive(Clone)]
struct ObservedView<V> {
    inner: V,
    traversals: Arc<AtomicUsize>,
}

impl<V: FileViewServicePort> FileViewServicePort for ObservedView<V> {
    fn open<'f, I>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &WalkRequest<'f>,
        scratch: &'f mut HtmlScratch,
    ) -> HtmlFile<'f, I>
    where
        I: Instruments,
    {
        self.inner.open(writer, request, scratch)
    }
    fn kind(&self, tree: &FileTree<impl Instruments>, at: Position) -> Kind {
        self.inner.kind(tree, at)
    }
    fn children<'t, K>(
        &self,
        tree: &'t FileTree<K>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'t, K, V>
    where
        K: Instruments,
    {
        self.inner.children(tree, at)
    }
    fn parent(&self, tree: &FileTree<impl Instruments>, at: Position) -> Position {
        self.inner.parent(tree, at)
    }
    fn elements(&self, tree: &FileTree<impl Instruments>) -> impl Iterator<Item = Position> {
        let _previous = self.traversals.fetch_add(1, Ordering::Relaxed);
        self.inner.elements(tree)
    }
    fn property<'t>(
        &self,
        tree: &'t FileTree<impl Instruments>,
        at: Position,
        property: Property,
    ) -> NameText<'t> {
        self.inner.property(tree, at, property)
    }
    fn target<'t>(&self, tree: &'t FileTree<impl Instruments>, at: Position) -> NameText<'t> {
        self.inner.target(tree, at)
    }
    fn span_at(&self, tree: &FileTree<impl Instruments>, at: Position) -> ByteSpan {
        self.inner.span_at(tree, at)
    }
    fn node_cell(&self, file: FileId, at: Position) -> NodeId {
        self.inner.node_cell(file, at)
    }
    fn word<K>(&self, words: &mut Dictionary<K>, text: NameText<'_>) -> Symbol
    where
        K: Instruments,
    {
        self.inner.word(words, text)
    }
}

#[test]
fn injected_view_traverses_once_per_writer() {
    let traversals = Arc::new(AtomicUsize::new(0));
    let view = ObservedView {
        inner: file_view::factory::new(QuietKit, ryo_language::CellsService),
        traversals: Arc::clone(&traversals),
    };
    let values = super::factory::new(QuietKit, view);
    run(CASES, Word::Succeeds, |source| {
        let count = check(&values, source);
        assert_eq!(traversals.swap(0, Ordering::Relaxed), 4);
        Ok(count)
    });
}
