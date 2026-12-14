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
    ByteSlice, Cells as _, CellsService, Count, FieldRequest, FileId, FrozenDictionary,
    Lookup as _, NameText, Position, SourcePath, TextId, WalkRequest,
};

#[derive(Clone, Copy, Debug)]
enum Scenario {
    WalkAndRead,
    InternWord,
}

type Input = Scenario;
type Value = std::borrow::Cow<'static, str>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("walks_html_and_reads_elements_and_properties"),
        word: Word::Succeeds,
        input: || Scenario::WalkAndRead,
        expect: Expect::Value(Value::Borrowed(" hi ")),
    },
    Case {
        name: CaseName("interns_word_into_file_dictionary"),
        word: Word::Succeeds,
        input: || Scenario::InternWord,
        expect: Expect::Value(Value::Borrowed("html")),
    },
];

/// Verify the parsed tree, source positions, node identities and resolved target.
fn check(view: &impl FileViewServicePort<QuietKit>, scenario: Scenario) -> Value {
    match scenario {
        Scenario::WalkAndRead => {
            let source = b"<!-- hi --><a href=\"help.html\">ok</a>";
            let request = WalkRequest {
                path: SourcePath::from("docs/sample.html"),
                file: FileId::from(5_u32),
                source: ByteSlice::from(source.as_slice()),
                fields: FieldRequest::Wanted,
            };
            let mut storage =
                ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
            let mut writer = ryo_language::writer(&mut storage, Count::from(32_usize));
            syntax()
                .read(SyntaxSource(source), request.path, &mut writer)
                .expect("HTML syntax");
            let mut scratch = HtmlScratch::default();
            let file = view.open(&mut writer, &request, &mut scratch);
            let tree = file.tree;
            let root = Position::from(0_u32);
            assert_eq!(view.kind(tree, root), Kind::Node(Node::SourceFile));
            assert_eq!(view.parent(tree, root), root);
            let comment = view
                .elements(tree)
                .find(|&at| view.kind(tree, at) == Kind::Node(Node::Comment))
                .expect("comment");
            let parent = view.parent(tree, comment);
            assert!(view.children(tree, parent).any(|at| at == comment));
            let span = view.span_at(tree, comment);
            assert_eq!((u32::from(span.start), u32::from(span.end)), (0, 11));
            let id = view.node_cell(file.file, comment);
            assert_eq!(CellsService.node_file(id), request.file);
            assert_eq!(CellsService.node_position(id), comment);
            let attribute = view
                .elements(tree)
                .find(|&at| view.kind(tree, at) == Kind::Node(Node::Attribute))
                .expect("href");
            assert_eq!(<&str>::from(view.target(tree, attribute)), "docs/help.html");
            Value::Owned(<&str>::from(view.property(tree, comment, Property::Value)).to_owned())
        }
        Scenario::InternWord => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &FrozenDictionary::default(),
            );
            let sym = view.word(&mut words, NameText::from("html"));
            let frozen = ryo_language::share(&words);
            let raw = <&[u8]>::from(frozen.text(TextId::from(u32::from(sym))));
            Value::Owned(
                std::str::from_utf8(raw)
                    .expect("dictionary text")
                    .to_owned(),
            )
        }
    }
}

fn subject(input: Input) -> Value {
    check(&super::factory::new(QuietKit, CellsService), input)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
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
