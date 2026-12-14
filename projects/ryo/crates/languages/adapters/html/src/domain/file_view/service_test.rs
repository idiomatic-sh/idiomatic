//! Read the completed file through the view selected by the worker.

use super::interface::FileViewServicePort;
use super::types::HtmlScratch;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Property};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::syntax;
use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{
    ByteSlice, ByteSpan, CellsService, Count, FieldRequest, FileId, FrozenDictionary, Lookup as _,
    NameText, NodeId, Offset, Position, SourcePath, Symbol, TextId, WalkRequest,
};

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
fn check(service: &impl FileViewServicePort<QuietKit>) {
    let source = b"<!-- hi --><a href=\"help.html\">ok</a>";
    let request = WalkRequest {
        path: SourcePath::from("docs/sample.html"),
        file: FileId::from(5_u32),
        source: ByteSlice::from(source.as_slice()),
        fields: FieldRequest::Wanted,
    };
    let mut storage = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut writer = ryo_language::writer(&mut storage, Count::from(32_usize));
    syntax()
        .read(SyntaxSource(source), request.path, &mut writer)
        .expect("HTML syntax");
    let mut scratch = HtmlScratch::default();
    assert_eq!(
        service.open(&mut writer, &request, &mut scratch).file,
        FileId::from(5_u32)
    );
    let tree = &storage;
    // The root, document, seven DOM nodes and thirteen property nodes precede four tokens.
    let expected = (0_u32..26).map(Position::from).collect::<Vec<_>>();
    assert_eq!(service.elements(tree).collect::<Vec<_>>(), expected);
    let comment = Position::from(2_u32);
    let attribute = Position::from(7_u32);
    assert_eq!(service.kind(tree, comment), Kind::Node(Node::Comment));
    assert_eq!(service.parent(tree, comment), Position::from(1_u32));
    assert_eq!(
        service.children(tree, comment).collect::<Vec<_>>(),
        [Position::from(10_u32)]
    );
    assert_eq!(
        service.span_at(tree, comment),
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(11_u32)
        }
    );
    assert_eq!(
        service.node_cell(request.file, comment),
        NodeId::from((5_u64 << 32_u32) | 2)
    );
    assert_eq!(
        service.target(tree, attribute),
        NameText::from("docs/help.html")
    );
    assert_eq!(
        service.property(tree, comment, Property::Value),
        NameText::from(" hi ")
    );
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    assert_eq!(
        service.word(&mut words, NameText::from("html")),
        Symbol::from(0_u32)
    );
}

/// Check a dictionary round trip independently of the numeric symbol.
fn subject(input: Input) -> Value {
    let view = super::factory::new(QuietKit, CellsService);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let symbol = view.word(&mut words, NameText::from(input));
    let frozen = ryo_language::share(&words);
    let raw = <&[u8]>::from(frozen.text(TextId::from(u32::from(symbol))));
    raw == input.as_bytes()
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit, CellsService));
    worker_measures_file_completion();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn worker_measures_file_completion() {
    let answer = crate::fixtures::reading::reading::<ryo_language::Comment>("<!-- hello -->");
    crate::domain::relations::collections::relations::fixtures::contract::check::<
        ryo_language::Comment,
    >(&answer);
    let point = ryo_replay::PointProbe::new("html.walk.finished");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let measured = point
        .verify_once(|| reader.read_at::<ryo_language::Comment>("doc.html", b"<!-- hello -->"))
        .expect("one completion on the worker");
    assert_eq!(measured.rows, Count::from(1_usize));
}
