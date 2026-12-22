//! The `references` service's cases, on trees written by hand: each answers what the service said, in full.
use super::interface::ReferencesServicePort;
use super::types::{AttributeTarget, CallTarget, Called, PathName, Usage};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::FileParts;
use crate::domain::model::types::ReadIndexes;
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;

use crate::domain::file_view::types::RustTree;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort as _;
use crate::domain::spelling::types::{Names, RustSpelling};
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::outbound::syntax::fixtures::{script, trees};
use ryo_language::ByteSpan;
use ryo_language::CallArgumentRow;
use ryo_language::DecoratesRow;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Integer;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::ReferenceRow;
use ryo_language::StaticCallRow;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;
use std::sync::atomic::Ordering;

/// What a row asks of the first path of a source.
#[derive(Clone, Copy)]
enum Question {
    /// Whether it writes exactly one name.
    Single,
    /// Whether it is a use of a name.
    Written,
}

/// The source, and what is asked of its first path.
type Input = (&'static str, Question);

/// What the service answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// How many names the path writes.
    Segments(usize),
    /// Whether it is a use of a name.
    Usage(Usage),
}
type Value = Answer;
type Failure = ();

fn subject(
    service: &impl ReferencesServicePort,
    (source, question): Input,
) -> Result<Value, Failure> {
    let (elements, _symbols, _) =
        script::table_of(&trees::tree_of(source).expect("a tree is written for the source"));
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let path: Position = Columns::positions(
        &crate::fixtures::contracts::columns(QuietKit),
        tree.elements,
    )
    .find(|at| {
        crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at) == Kind::Node(Node::Path)
    })
    .ok_or(())?;
    Ok(match question {
        Question::Single => Answer::Segments(service.segments(&tree, path).count()),
        Question::Written => Answer::Usage(service.is_written_use(&tree, path)),
    })
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_path_of_one_name_is_single"),
        word: Word::Succeeds,
        input: || ("fn f() { g(); }", Question::Single),
        expect: Expect::Value(Answer::Segments(1)),
    },
    Case {
        name: CaseName("a_path_of_two_names_is_not_single"),
        word: Word::Succeeds,
        input: || ("fn f() { a::g(); }", Question::Single),
        expect: Expect::Value(Answer::Segments(2)),
    },
    Case {
        name: CaseName("a_path_in_a_call_is_a_written_use"),
        word: Word::Succeeds,
        input: || ("fn f() { g(); }", Question::Written),
        expect: Expect::Value(Answer::Usage(Usage::Written)),
    },
    Case {
        name: CaseName("a_path_in_a_use_is_not"),
        word: Word::Succeeds,
        input: || ("use a::b;", Question::Written),
        expect: Expect::Value(Answer::Usage(Usage::Skipped)),
    },
];

#[test]
fn succeeds() {
    early_drop();
    let service = crate::fixtures::contracts::references(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| subject(&service, input));
}

fn attribute_spellings(service: &impl ReferencesServicePort) {
    let (elements, mut symbols, source) = script::table_of(&crate::scripted_tree!(SourceFile {
        Attr { Pound("#"), LBrack("["), PathMeta { Path { Ident("inline") } }, RBrack("]") },
        Attr { Pound("#"), LBrack("["), TokenTreeMeta { Path { Ident("derive") }, TokenTree { LParen("("), Ident("Clone"), Comma(","), Whitespace(" "), Ident("Debug"), RParen(")") } }, RBrack("]") }
    }));
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let reads = crate::fixtures::contracts::columns(QuietKit);
    let attributes = reads.positions(elements.as_ref()).filter(|at| {
        crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at) == Kind::Node(Node::Attr)
    });
    let arguments = attributes
        .map(|at| service.attribute_arguments(&tree, &mut symbols, at))
        .collect::<Vec<_>>();
    let names =
        arguments
            .into_iter()
            .map(|arguments| {
                let SymbolText::Text(text) = crate::domain::spelling::factory::new(QuietKit)
                    .text_of(&symbols, tree.source, arguments)
                else {
                    panic!("expected an argument spelling")
                };
                <&str>::from(text).to_owned()
            })
            .collect::<Vec<_>>();
    assert_eq!(names, ["", "Clone, Debug"]);
}

/// Check the spelling regardless of whether the path needed assembly.
fn spelling<'a>(symbols: &'a Names, tree: &RustTree<'a>, value: RustSpelling) -> &'a str {
    let SymbolText::Text(text) =
        crate::domain::spelling::factory::new(QuietKit).text_of(symbols, tree.source, value)
    else {
        panic!("readable name")
    };
    text.into()
}

fn check(service: &impl ReferencesServicePort) {
    attribute_spellings(service);
    qualified_paths(service);
    let (elements, mut symbols, source) = script::table_of(&crate::scripted_tree!(SourceFile {
        Attr { Pound("#"), LBrack("["), PathMeta { Path { PathSegment { NameRef { Ident("x") } } } }, RBrack("]") },
        CallExpr {
            PathExpr { Path {
                Path { PathSegment { NameRef { Ident("a") } } },
                Colon2("::"), PathSegment { NameRef { Ident("b") } }
            } },
            ArgList { LParen("("), PathExpr { Path { PathSegment { NameRef { Ident("y") } } } }, RParen(")") }
        }
    }));
    let file = FileId::from(0);
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(source.as_bytes()),
        file,
    };
    let pos = Position::from;
    let segments = service
        .segments(&tree, pos(8))
        .map(|value| spelling(&symbols, &tree, value))
        .collect::<Vec<_>>();
    assert_eq!(segments, ["a", "b"]);
    let PathName::Named(path) = service.name(&tree, &mut symbols, pos(8)) else {
        panic!("name")
    };
    assert_eq!(spelling(&symbols, &tree, path), "a::b");
    assert_eq!(service.is_written_use(&tree, pos(9)), Usage::Skipped);
    let CallTarget::Target(Called { callee, target }) = service.called(&tree, &mut symbols, pos(6))
    else {
        panic!("called")
    };
    assert_eq!(callee, pos(7));
    assert_eq!(spelling(&symbols, &tree, target), "a::b");
    let AttributeTarget::Target(attr) = service.attribute_target(&tree, &mut symbols, pos(1))
    else {
        panic!("attribute")
    };
    assert_eq!(spelling(&symbols, &tree, attr), "x");
    let empty = service.attribute_arguments(&tree, &mut symbols, pos(1));
    assert_eq!(spelling(&symbols, &tree, empty), "");
    assert_eq!(
        spelling(&symbols, &tree, service.passed(&tree, pos(15))),
        "y"
    );
    assert_eq!(service.passed(&tree, pos(7)), RustSpelling::Missing);
    let mut words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
    let [attr_word, target_word, arg, blank] = ["x", "a::b", "y", ""].map(|text| {
        Symbol::from(u32::from(Dictionaries::intern(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &mut words,
            TextBytes::from(text.as_bytes()),
        )))
    });
    let mut input = FileParts {
        tree,
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let (expected_refs, expected_call, expected_arg, expected_attr) =
        expected_rows(attr_word, target_word, arg, blank);
    assert_eq!(
        service
            .reference_rows((&mut input).into(), &mut words)
            .collect::<Vec<_>>(),
        expected_refs
    );
    assert_eq!(
        service
            .static_call_rows((&mut input).into(), &mut words)
            .collect::<Vec<_>>(),
        expected_call
    );
    assert_eq!(
        service
            .call_argument_rows((&mut input).into(), &mut words)
            .collect::<Vec<_>>(),
        expected_arg
    );
    assert_eq!(
        service
            .decorates_rows(input, &mut words)
            .collect::<Vec<_>>(),
        expected_attr
    );
}

/// Independent rows for the hand-written `#[x]a::b(y)` tree.
fn expected_rows(
    attr: Symbol,
    target: Symbol,
    arg: Symbol,
    blank: Symbol,
) -> (
    [ReferenceRow; 3],
    [StaticCallRow; 1],
    [CallArgumentRow; 1],
    [DecoratesRow; 1],
) {
    let file = FileId::from(0);
    let node = NodeId::from;
    let span = |start, end| ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    };
    let owner = node(0);
    (
        [
            ReferenceRow {
                occurrence: node(3),
                owner,
                target: attr,
                file,
                span: span(2, 3),
            },
            ReferenceRow {
                occurrence: node(8),
                owner,
                target,
                file,
                span: span(4, 8),
            },
            ReferenceRow {
                occurrence: node(16),
                owner,
                target: arg,
                file,
                span: span(9, 10),
            },
        ],
        [StaticCallRow {
            occurrence: node(7),
            owner,
            target,
            file,
            span: span(4, 8),
        }],
        [CallArgumentRow {
            call: node(7),
            position: Integer::from(0),
            expression: node(15),
            passes: arg,
            file,
            span: span(9, 10),
        }],
        [DecoratesRow {
            occurrence: node(1),
            declaration: owner,
            ordinal: Integer::from(0),
            target: attr,
            arguments: blank,
            file,
            span: span(0, 4),
        }],
    )
}

/// Preserve raw identifier prefixes and omit type arguments and type-only qualifiers.
fn qualified_paths(service: &impl ReferencesServicePort) {
    let (elements, mut symbols, source) = script::table_of(&crate::scripted_tree!(SourceFile {
        Path {
            Path { PathSegment { NameRef { Ident("r#type") }, GenericArgList { Colon2("::"), LAngle("<"), Ident("B"), RAngle(">") } } },
            Colon2("::"), PathSegment { NameRef { Ident("r#match") } }
        },
        Path {
            Path { PathSegment { LAngle("<"), Ident("T"), AsKw(" as "), Ident("Tr"), RAngle(">") } },
            Colon2("::"), PathSegment { NameRef { Ident("x") } }
        }
    }));
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let first = Position::from(1);
    let second = Position::from(8);
    let parts = service
        .segments(&tree, first)
        .map(|value| spelling(&symbols, &tree, value))
        .collect::<Vec<_>>();
    assert_eq!(parts, ["r#type", "r#match"]);
    let PathName::Named(path) = service.name(&tree, &mut symbols, first) else {
        panic!("raw path")
    };
    assert_eq!(spelling(&symbols, &tree, path), "r#type::r#match");
    let tail = service
        .segments(&tree, second)
        .map(|value| spelling(&symbols, &tree, value))
        .collect::<Vec<_>>();
    assert_eq!(tail, ["x"]);
}

/// A reader can stop as soon as it has a match. The clock must close with the iterator.
fn early_drop() {
    let kit = CountingKit {
        point: Some("ryo_rust::domain::references::service::ReferenceWriter.reference_rows".into()),
        ..CountingKit::default()
    };
    let service = crate::fixtures::contracts::references(kit.clone());
    let (elements, mut symbols, source) = script::table_of(&crate::scripted_tree!(SourceFile {
        Path { PathSegment { NameRef { Ident("one") } } }, Path { PathSegment { NameRef { Ident("two") } } }
    }));
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let mut words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
    let input = FileParts {
        tree,
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut rows = service.reference_rows(input, &mut words);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 0);
    assert_eq!(rows.next().expect("first path").occurrence, NodeId::from(1));
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 0);
    drop(rows);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
}
