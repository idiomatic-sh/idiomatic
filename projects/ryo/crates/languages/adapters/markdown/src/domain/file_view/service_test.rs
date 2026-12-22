//! The `file_view` service's cases: decoded text storage, slice extraction, target resolution, and heading level reads.
use super::interface::{FileViewReadServicePort, FileViewServicePort};
use super::types::{
    DecodedTokenTexts, Decodings, HeadingLevel, JoinedTarget, MarkdownDecodedText, MarkdownFile,
    MarkdownScratch, MarkdownSyntax, MarkerName, Modelled, RowText, TextSlice, TextSlices,
    TokenSpan,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind, Level};
use crate::fixtures::contract as fixtures_contract;
use crate::fixtures::contract::{ProseExpectedRow, QuietKit};
use crate::inbound::use_cases::walk::fixtures;
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::ByteSpan;
use ryo_language::CatalogMembership;
use ryo_language::CellKind;
use ryo_language::CellsServicePort as _;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::FieldCode;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::RelationsItem;
use ryo_language::Symbol;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as Targets;
use ryo_language::author::concepts::targets::types::ResolvedTarget;
use ryo_language::author::concepts::targets::types::TargetReach;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Scenario exercising `FileViewService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Extracts written text and heading level from a minimal synthetic tree.
    HeadingLevel,
    /// Records and retrieves decoded token text by span.
    DecodedSpan,
    /// Resolves a relative parent link with fragment without allocating after warmup.
    RelativeTarget,
}

/// Scenario input.
type Input = Scenario;
/// Rendered answer string.
type Value = Cow<'static, str>;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reads_written_text_and_heading_level"),
        word: Word::Succeeds,
        input: || Scenario::HeadingLevel,
        expect: Expect::Value(Cow::Borrowed("## hi\n|2")),
    },
    Case {
        name: CaseName("records_and_reads_decoded_token_text"),
        word: Word::Succeeds,
        input: || Scenario::DecodedSpan,
        expect: Expect::Value(Cow::Borrowed("decoded-code")),
    },
    Case {
        name: CaseName("resolves_relative_link_with_parent_segment"),
        word: Word::Succeeds,
        input: || Scenario::RelativeTarget,
        expect: Expect::Value(Cow::Borrowed("guide.md#setup")),
    },
];

/// Builds a synthetic heading tree and reads its written text and heading level.
fn check_heading_level() -> Value {
    let view = crate::fixtures::contracts::build_view(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
    );
    let source = b"## hi\n";
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut decodings = Decodings::default();
    {
        let builder = TreeRead::writer(&mut tree, Count::from(64_usize));
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Root)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Heading)),
            FieldCode::from(Field::Children),
            Offset::from(0_u32),
        );
        builder.token(
            syntax_types::kind_bits(Kind::Extra(Extra::Markup)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
        view.record(
            &mut decodings,
            Offset::from(0_u32),
            Offset::from(3_u32),
            NameText::from("2"),
        );
        builder.token(
            syntax_types::kind_bits(Kind::Node(Node::Text)),
            FieldCode::from(Field::Children),
            Offset::from(3_u32),
            Offset::from(5_u32),
        );
        builder.leave_node(Offset::from(6_u32));
        builder.leave_node(Offset::from(6_u32));
        let _: &FileColumns = TreeRead::finished(builder).as_ref();
    }
    let syntax = MarkdownSyntax {
        table: tree.as_ref(),
        text: ByteSlice::from(&source[..]),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let heading = Position::from(1_u32);
    let text = <&str>::from(view.written(&syntax, heading));
    let level = match view.level_of(&syntax, heading) {
        HeadingLevel::Level(lvl) => lvl.0,
        HeadingLevel::NotHeading => 0,
    };
    Cow::Owned(format!("{text}|{level}"))
}

/// Builds a synthetic inline-code tree and reads its recorded decoded text.
fn check_decoded_span() -> Value {
    let view = crate::fixtures::contracts::build_view(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
    );
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut decodings = Decodings::default();
    {
        let builder = TreeRead::writer(&mut tree, Count::from(64_usize));
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Root)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        builder.token(
            syntax_types::kind_bits(Kind::Node(Node::InlineCode)),
            FieldCode::from(Field::Children),
            Offset::from(0_u32),
            Offset::from(5_u32),
        );
        view.record(
            &mut decodings,
            Offset::from(0_u32),
            Offset::from(5_u32),
            NameText::from("decoded-code"),
        );
        builder.leave_node(Offset::from(5_u32));
        let _: &FileColumns = TreeRead::finished(builder).as_ref();
    }
    let syntax = MarkdownSyntax {
        table: tree.as_ref(),
        text: ByteSlice::from(&b"`abc`"[..]),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let code = Position::from(1_u32);
    let value = match view.decoded(&syntax, code) {
        MarkdownDecodedText::Recorded(text) => <&str>::from(text),
        MarkdownDecodedText::Unrecorded => "",
    };
    Cow::Owned(value.to_owned())
}

/// Runs one `FileViewService` scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::HeadingLevel => check_heading_level(),
        Scenario::DecodedSpan => check_decoded_span(),
        Scenario::RelativeTarget => {
            let mut out = RowText::default();
            let mut joined = JoinedTarget::default();
            let mut parts = TextSlices::default();
            crate::fixtures::contracts::build_view(
                QuietKit,
                ryo_provider_fixtures::dictionaries(QuietKit),
            )
            .resolve_target(
                SourcePath::from("docs/a.md"),
                NameText::from("../guide.md#setup"),
                &mut out,
                &mut joined,
                &mut parts,
            );
            Cow::Owned(out.0)
        }
    }
}

#[test]
fn succeeds() {
    the_parser_model_and_inline_reader_use_the_same_view();
    worker_uses_the_selected_view_throughout_the_walk();
    assert_eq!(
        contract::measured::<ryo_language::Comment>(
            "markdown.walk.finished",
            1,
            "comment/input.md",
            include_bytes!("../../../tests/fixtures/relations/comment/input.md")
        ),
        3
    );
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        256_u32,
        |offset, file, at| tagged_node(*offset, file, at),
        ryo_language::author::concepts::targets::factory::new(QuietKit),
    ));
    let targets = ObservedTargets(
        Arc::default(),
        ryo_language::author::concepts::targets::factory::new(QuietKit),
    );
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        256_u32,
        |offset, file, at| tagged_node(*offset, file, at),
        targets.clone(),
    ));
    assert_eq!(targets.0.load(Ordering::Relaxed), 1);
    cases::run(CASES, Word::Succeeds, |scenario| Ok(subject(scenario)));
}

/// Use a distinct node namespace while retaining the fixture's position numbering.
fn tagged_node(offset: u32, file: FileId, at: Position) -> NodeId {
    ryo_provider_fixtures::cells(QuietKit).node_id(FileId::from(u32::from(file) + offset), at)
}

/// Observe the selected target classifier independently of the row buffer.
#[derive(Clone)]
struct ObservedTargets<T>(Arc<AtomicUsize>, T);

impl<T: Targets> Targets for ObservedTargets<T> {
    fn reach_of(&self, written: WrittenTarget<'_>) -> TargetReach {
        let _prior = self.0.fetch_add(1, Ordering::Relaxed);
        self.1.reach_of(written)
    }
    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: WrittenTarget<'_>,
    ) -> ResolvedTarget {
        self.1.resolve_target(located, written)
    }
}

/// Compare the view with a two-level tree and a literal decoded marker.
fn check<V>(service: &V)
where
    V: FileViewServicePort<Instruments = QuietKit>,
{
    let (start, end) = (Offset::from(0_u32), Offset::from(2_u32));
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let sink = TreeRead::writer(&mut tree, Count::from(16_usize));
    sink.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Root)),
        FieldCode::from(Field::None),
        start,
    );
    sink.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Heading)),
        FieldCode::from(Field::Children),
        start,
    );
    sink.token(
        syntax_types::kind_bits(Kind::Extra(Extra::Markup)),
        FieldCode::from(Field::None),
        start,
        end,
    );
    sink.leave_node(end);
    sink.leave_node(end);
    let mut scratch = MarkdownScratch::default();
    let mut decoded = Decodings::default();
    let expected = Decodings {
        places: HashMap::from([(
            TokenSpan { start, end },
            TextSlice {
                start: Count::from(0_usize),
                end: Count::from(1_usize),
            },
        )]),
        text: DecodedTokenTexts("2".to_owned()),
    };
    assert_ne!(decoded, expected);
    service.record(&mut decoded, start, end, NameText::from("2"));
    assert_eq!(decoded, expected);
    scratch.parser.decodings = decoded;
    let request = WalkRequest {
        source: ByteSlice::from(&b"##"[..]),
        file: FileId::from(4_u32),
        path: SourcePath::from("doc/a.md"),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    assert_eq!(
        V::Reader::from((service, &mut scratch))
            .open(TreeRead::finished(sink).as_ref(), &request)
            .modelled,
        Modelled::Waiting
    );
    let syntax = &MarkdownSyntax {
        table: tree.as_ref(),
        text: request.source,
        file: request.file,
        path: request.path,
        decodings: &scratch.parser.decodings,
    };
    let (heading, marker) = (Position::from(1_u32), Position::from(2_u32));
    assert_eq!(service.kind(syntax, heading), Kind::Node(Node::Heading));
    assert_eq!(
        service.children(syntax, heading).collect::<Vec<_>>(),
        [marker]
    );
    assert_eq!(service.parent(syntax, marker), heading);
    assert_eq!(service.between(syntax, start, end), NameText::from("##"));
    assert_eq!(service.written(syntax, heading), NameText::from("##"));
    let two = NameText::from("2");
    assert_eq!(
        service.decoded(syntax, marker),
        MarkdownDecodedText::Recorded(two)
    );
    assert_eq!(service.named_by(syntax, heading), MarkerName::Named(two));
    assert_eq!(
        service.level_of(syntax, heading),
        HeadingLevel::Level(Level(2))
    );
    assert_eq!(service.span_at(syntax, heading), ByteSpan { start, end });
    assert_eq!(
        service.node_cell(syntax, heading),
        NodeId::from(0x104_0000_0001_u64)
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    assert_eq!(
        service.word(&mut words, NameText::from("##")),
        Symbol::from(0_u32)
    );
    let mut out = RowText::default();
    let target = RowText("doc/b.md".to_owned());
    assert_ne!(out, target);
    service.resolve_target(
        request.path,
        NameText::from("b.md"),
        &mut out,
        &mut JoinedTarget::default(),
        &mut TextSlices::default(),
    );
    assert_eq!(out, target);
}

/// Calls that distinguish opening, parsing, section discovery and prose extraction.
#[derive(Default)]
struct Calls {
    opens: AtomicUsize,
    recordings: AtomicUsize,
    levels: AtomicUsize,
    traversals: AtomicUsize,
    words: AtomicUsize,
    nodes: AtomicUsize,
    spans: AtomicUsize,
    written: AtomicUsize,
    resolutions: AtomicUsize,
}

/// Delegate the entire contract while observing which worker consumers use this view.
#[derive(Clone)]
struct ObservedView<V> {
    inner: V,
    calls: Arc<Calls>,
}

impl<V: FileViewServicePort<Instruments = QuietKit>> FileViewServicePort for ObservedView<V> {
    type Instruments = QuietKit;
    type Reader<'worker, 'f>
        = ObservedReader<'worker, 'f, Self>
    where
        Self: 'worker;

    fn kind(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Kind {
        self.inner.kind(syntax, at)
    }
    fn children<'f>(
        &self,
        syntax: &MarkdownSyntax<'f>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, V> {
        let _prior = self.calls.traversals.fetch_add(1, Ordering::Relaxed);
        self.inner.children(syntax, at)
    }
    fn parent(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Position {
        self.inner.parent(syntax, at)
    }
    fn between<'f>(&self, syntax: &MarkdownSyntax<'f>, start: Offset, end: Offset) -> NameText<'f> {
        self.inner.between(syntax, start, end)
    }
    fn written<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> NameText<'f> {
        let _prior = self.calls.written.fetch_add(1, Ordering::Relaxed);
        self.inner.written(syntax, at)
    }
    fn decoded<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> MarkdownDecodedText<'f> {
        self.inner.decoded(syntax, at)
    }
    fn named_by<'f>(&self, syntax: &MarkdownSyntax<'f>, at: Position) -> MarkerName<'f> {
        self.inner.named_by(syntax, at)
    }
    fn level_of(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> HeadingLevel {
        let _prior = self.calls.levels.fetch_add(1, Ordering::Relaxed);
        self.inner.level_of(syntax, at)
    }
    fn span_at(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> ByteSpan {
        let _prior = self.calls.spans.fetch_add(1, Ordering::Relaxed);
        self.inner.span_at(syntax, at)
    }
    fn node_cell(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> NodeId {
        let _prior = self.calls.nodes.fetch_add(1, Ordering::Relaxed);
        self.inner.node_cell(syntax, at)
    }
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let _prior = self.calls.words.fetch_add(1, Ordering::Relaxed);
        self.inner.word(words, text)
    }
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>) {
        let _prior = self.calls.recordings.fetch_add(1, Ordering::Relaxed);
        self.inner.record(decodings, start, end, text);
    }
    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: NameText<'_>,
        out: &mut RowText,
        joined: &mut JoinedTarget,
        parts: &mut TextSlices,
    ) {
        let _prior = self.calls.resolutions.fetch_add(1, Ordering::Relaxed);
        self.inner
            .resolve_target(located, written, out, joined, parts);
    }
}

/// Opens a file through the observed worker.
struct ObservedReader<'worker, 'f, W> {
    /// Instrumented test worker.
    worker: &'worker W,
    /// Reusable file storage.
    scratch: &'f mut MarkdownScratch,
}

impl<'worker, 'f, W> From<(&'worker W, &'f mut MarkdownScratch)>
    for ObservedReader<'worker, 'f, W>
{
    fn from((worker, scratch): (&'worker W, &'f mut MarkdownScratch)) -> Self {
        Self { worker, scratch }
    }
}

impl<'f, V> FileViewReadServicePort<'f, QuietKit> for ObservedReader<'_, 'f, ObservedView<V>>
where
    V: FileViewServicePort<Instruments = QuietKit>,
{
    fn open(self, table: &'f FileColumns, request: &WalkRequest<'f>) -> MarkdownFile<'f> {
        let _prior = self.worker.calls.opens.fetch_add(1, Ordering::Relaxed);
        V::Reader::from((&self.worker.inner, self.scratch)).open(table, request)
    }
}

/// Check both the reference positions and the namespace of every node column.
/// The fixture oracle compares preorder positions independently of the file bits.
fn check_worker<Item>(
    view: impl FileViewServicePort<Instruments = QuietKit>,
    namespace: FileId,
    fixture: Source,
) -> usize
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let words = ryo_provider_fixtures::dictionaries(QuietKit);
    let lookup = FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone();
    let worker = crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_provider_fixtures::cells(QuietKit),
                source: crate::lib_test::wiring::source(QuietKit),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    words.clone(),
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                relations: ryo_language::author::concepts::targets::factory::new(QuietKit),
            },
            constructors: (
                crate::outbound::syntax::adapters::pulldown_cmark::factory::new,
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                move |_, _, _, _, _| view,
                crate::domain::buffers::factory::new,
                crate::factory::build_readers,
            ),
        },
    );
    contract::check_with(fixture, Item::KINDS, |shown, bytes| {
        let summary = FillProbe::new(&worker, QuietKit)
            .fill(
                SourcePath::from(shown),
                ByteSlice::from(bytes),
                Item::RELATION,
                fixtures::all_columns(Count::from(Item::TYPED_COLUMNS.len())),
            )
            .expect("complete relation");
        for (column, kind) in summary.sink.columns.iter().zip(Item::KINDS) {
            if *kind == CellKind::Node {
                for &raw in column {
                    assert_eq!(
                        ryo_provider_fixtures::cells(QuietKit).node_file(NodeId::from(raw)),
                        namespace,
                        "{shown}"
                    );
                }
            }
        }
        summary
    })
}

/// Every reader uses the selected view for all node columns, including owners.
fn check_reader<Item>(path: &'static str, source: &'static [u8], rows: usize) -> Arc<Calls>
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    assert_eq!(
        check_worker::<Item>(
            crate::fixtures::contracts::build_view(
                QuietKit,
                ryo_provider_fixtures::dictionaries(QuietKit)
            ),
            FileId::from(0_u32),
            Source::fixture(Item::RELATION, path, source)
        ),
        rows
    );
    let calls = Arc::new(Calls::default());
    let view = ObservedView {
        inner: super::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            256_u32,
            |offset, file, at| tagged_node(*offset, file, at),
            ryo_language::author::concepts::targets::factory::new(QuietKit),
        ),
        calls: Arc::clone(&calls),
    };
    assert_eq!(
        check_worker::<Item>(
            view,
            FileId::from(256_u32),
            Source::fixture(Item::RELATION, path, source)
        ),
        rows
    );
    let node_columns = Item::KINDS
        .iter()
        .filter(|&&kind| kind == CellKind::Node)
        .count();
    assert_eq!(calls.opens.load(Ordering::Relaxed), 1);
    assert_eq!(calls.nodes.load(Ordering::Relaxed), node_columns * rows);
    calls
}

/// Exercise every reader with an alternate node encoder.
fn worker_uses_the_selected_view_throughout_the_walk() {
    macro_rules! read {
        ($item:ident,$path:literal,$rows:literal) => {
            check_reader::<ryo_language::$item>(
                concat!($path, "/input.md"),
                include_bytes!(concat!(
                    "../../../tests/fixtures/relations/",
                    $path,
                    "/input.md"
                )),
                $rows,
            )
        };
    }
    let comments = read!(Comment, "comment", 3);
    assert_eq!(comments.written.load(Ordering::Relaxed), 3);
    assert_eq!(comments.spans.load(Ordering::Relaxed), 3);
    assert_eq!(comments.levels.load(Ordering::Relaxed), 0);
    let locations = read!(SourceLocation, "source_location", 14);
    assert_eq!(locations.spans.load(Ordering::Relaxed), 14);
    let references = read!(Reference, "reference", 7);
    assert_eq!(references.resolutions.load(Ordering::Relaxed), 7);
    let scopes = read!(Scope, "scope", 6);
    assert_eq!(scopes.spans.load(Ordering::Relaxed), 12);
    let literals = read!(StringLiteral, "string_literal", 3);
    assert_eq!(literals.spans.load(Ordering::Relaxed), 3);
    assert_eq!(literals.levels.load(Ordering::Relaxed), 0);
    let definitions = read!(Defines, "defines", 8);
    assert_eq!(definitions.words.load(Ordering::Relaxed), 16);
    let prose = read!(Prose, "prose", 11);
    assert_eq!(prose.words.load(Ordering::Relaxed), 11);
    assert_eq!(prose.spans.load(Ordering::Relaxed), 24);
}

/// One heading has one decoded marker and three nodes including the root and section.
/// Both the word check and the prose writer traverse it and read its text.
fn the_parser_model_and_inline_reader_use_the_same_view() {
    let fixture = Source::sample(
        b"# Title\n",
        fixtures_contract::expected_rows(&[ProseExpectedRow {
            id: fixtures_contract::node(2),
            owner: fixtures_contract::node(0),
            text: fixtures_contract::name("Title"),
            file: fixtures_contract::file(crate::fixtures::reading::SHOWN),
            span: fixtures_contract::span((1, 1), (2, 1)),
        }])
        .rows,
    );
    let calls = Arc::new(Calls::default());
    let view = ObservedView {
        inner: super::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            256_u32,
            |offset, file, at| tagged_node(*offset, file, at),
            ryo_language::author::concepts::targets::factory::new(QuietKit),
        ),
        calls: Arc::clone(&calls),
    };
    assert_eq!(
        check_worker::<ryo_language::Prose>(view, FileId::from(256_u32), fixture),
        1
    );
    assert_eq!(calls.recordings.load(Ordering::Relaxed), 1);
    assert_eq!(calls.levels.load(Ordering::Relaxed), 3);
    assert_eq!(calls.traversals.load(Ordering::Relaxed), 2);
    assert_eq!(calls.written.load(Ordering::Relaxed), 2);
}
