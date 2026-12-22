//! Read the completed file through the view selected by the worker.
use super::interface::{FileViewReadServicePort as _, FileViewServicePort};
use super::types::HtmlScratch;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Property};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::outbound::syntax::fixtures::contract;
use ryo_language::ByteSpan;
use ryo_language::Comment;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("interns_word_into_file_dictionary"),
    word: Word::Succeeds,
    input: || "html",
    expect: Expect::Value(true),
}];

/// Verify the parsed tree, source positions, node identities and resolved target.
fn check<V>(service: &V)
where
    V: FileViewServicePort<QuietKit>,
{
    // A known tree keeps the ordered traversal contract independent of the parser layout.
    let mut sample = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut sample, Count::from(3_usize));
    builder.enter_node(1.into(), 0.into(), 0.into());
    builder.token(2.into(), 0.into(), 0.into(), 1.into());
    builder.token(2.into(), 0.into(), 1.into(), 2.into());
    builder.leave_node(2.into());
    let table = TreeRead::finished(builder).as_ref();
    let root = Position::from(0_u32);
    let first = Position::from(1_u32);
    let second = Position::from(2_u32);
    assert_eq!(
        service.elements(table).collect::<Vec<_>>(),
        [root, first, second]
    );
    assert_eq!(service.parent(table, second), Position::from(0_u32));
    assert_eq!(
        service.children(table, root).collect::<Vec<_>>(),
        [first, second]
    );
    assert_eq!(
        service.node_cell(FileId::from(5_u32), second),
        NodeId::from(5002_u64)
    );

    let source = b"<!-- hi --><a href=\"help.html\">ok</a>";
    let request = WalkRequest {
        path: SourcePath::from("docs/sample.html"),
        file: FileId::from(5_u32),
        source: ByteSlice::from(source.as_slice()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let mut storage = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = TreeRead::writer(&mut storage, Count::from(32_usize));
    contract::read(&contracts::syntax(), writer, &request).expect("HTML syntax");
    let mut scratch = HtmlScratch::default();
    assert_eq!(
        V::Reader::from((service, &mut scratch))
            .open(TreeRead::finished(writer).as_ref(), &request)
            .file,
        FileId::from(5_u32)
    );
    let tree = &storage;
    let count = u32::try_from(usize::from(FileSummary::from(tree.as_ref()).elements))
        .expect("small sample");
    let find = |node| {
        (0_u32..count)
            .map(Position::from)
            .find(|&at| {
                crate::domain::syntax::types::kind_of(Element::from((tree.as_ref(), at)).kind)
                    == Kind::Node(node)
            })
            .expect("sample node")
    };
    let comment = find(Node::Comment);
    let attribute = find(Node::Attribute);
    assert_eq!(
        service.kind(tree.as_ref(), comment),
        Kind::Node(Node::Comment)
    );
    assert_eq!(
        service.span_at(tree.as_ref(), comment),
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(11_u32)
        }
    );
    assert_eq!(
        service.target(tree.as_ref(), attribute),
        NameText::from("docs/help.html")
    );
    assert_eq!(
        service.property(tree.as_ref(), comment, Property::Value),
        NameText::from(" hi ")
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    assert_eq!(
        service.word(&mut words, NameText::from("html")),
        Symbol::from(0_u32)
    );
}

/// Distinguish the selected encoder from the catalog default.
fn numbered(scale: u64, file: FileId, at: Position) -> NodeId {
    NodeId::from(scale * u64::from(u32::from(file)) + u64::from(u32::from(at)))
}

/// Check a dictionary round trip independently of the numeric symbol.
fn subject(input: Input) -> Value {
    let view = super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        1000_u64,
        |scale, file, at| numbered(*scale, file, at),
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let symbol = view.word(&mut words, NameText::from(input));
    let frozen = &words;
    let raw = <&[u8]>::from(TextBytes::from(&frozen[TextId::from(u32::from(symbol))]));
    raw == input.as_bytes()
}

#[test]
fn succeeds() {
    let answer = crate::fixtures::reading::reading::<Comment>("<!-- hello -->");
    crate::domain::relations::collections::relations::fixtures::contract::check::<Comment>(&answer);
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        1000_u64,
        |scale, file, at| numbered(*scale, file, at),
    ));
    worker_measures_file_completion("html.walk.finished");
    worker_measures_file_completion(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::file_view::service::FileViewService.open"
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn worker_measures_file_completion(name: &'static str) {
    let point = PointProbe::new(name);
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let measured = point
        .verify_once(|| reader.read_at::<Comment>("doc.html", b"<!-- hello -->"))
        .expect("one completion on the worker");
    crate::domain::relations::collections::relations::fixtures::contract::check::<Comment>(
        &measured.answer,
    );
    assert_eq!(measured.rows, Count::from(1_usize));
}
