//! The `references` service's cases, on trees written by hand: each answers what the service said, in full.

use super::interface::ReferencesServicePort;
use crate::domain::nodes::types::Node;
use crate::fixtures::contract::QuietKit;
use ryo_language::{
    CallArgumentRow, DecoratesRow, Position, ReferenceRow, StaticCallRow, Symbol, Tree,
};

use super::types::{Called, Usage};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kind;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;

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
        table_of(&tree_of(source).expect("a tree is written for the source"));
    let tree = Tree {
        elements: &elements,
        source: ryo_language::ByteSlice::from(source.as_bytes()),
        file: ryo_language::FileId::from(0),
    };
    let path: Position =
        ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
            .find(|at| kind(&tree, *at) == Kind::Node(Node::Path))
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
    let service = super::factory::new(
        QuietKit,
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        ryo_language::NamesService,
        crate::domain::scopes::factory::new(QuietKit, ryo_language::CellsService),
    );
    check(&service);
    run(CASES, Word::Succeeds, |input| subject(&service, input));
}

fn attribute_spellings(service: &impl ReferencesServicePort) {
    use ryo_language::{
        ElementReads as _, ElementReadsService, SymbolTable as _, SymbolTableService, SymbolText,
    };
    let (elements, mut symbols, source) = table_of(&crate::scripted_tree!(SourceFile {
        Attr { Pound("#"), LBrack("["), PathMeta { Path { Ident("inline") } }, RBrack("]") },
        Attr { Pound("#"), LBrack("["), TokenTreeMeta { Path { Ident("derive") }, TokenTree { LParen("("), Ident("Clone"), Comma(","), Whitespace(" "), Ident("Debug"), RParen(")") } }, RBrack("]") }
    }));
    let tree = Tree {
        elements: &elements,
        source: ryo_language::ByteSlice::from(source.as_bytes()),
        file: ryo_language::FileId::from(0),
    };
    let attributes = ElementReadsService
        .positions(&elements)
        .filter(|at| kind(&tree, *at) == Kind::Node(Node::Attr));
    let arguments = attributes
        .map(|at| service.attribute_arguments(&tree, &mut symbols, at))
        .collect::<Vec<_>>();
    // A path-only attribute uses the canonical empty symbol.
    let empty = SymbolTableService.intern_derived(
        &mut symbols,
        tree.source,
        ryo_language::NameText::from(""),
    );
    assert_eq!(arguments.first(), Some(&empty));
    let written = crate::domain::syntax::service::written(
        &tree,
        &mut symbols,
        ryo_language::Offset::from(18),
        ryo_language::Offset::from(30),
    );
    assert_eq!(arguments.get(1), Some(&written));
    let names = arguments
        .into_iter()
        .map(|arguments| {
            let SymbolText::Text(text) =
                SymbolTableService.text_of(&symbols, tree.source, arguments)
            else {
                panic!("expected an argument spelling")
            };
            <&str>::from(text).to_owned()
        })
        .collect::<Vec<_>>();
    assert_eq!(names, ["", "Clone, Debug"]);
}

/// The two symbol spaces are independent. Seed each from the expected spelling.
fn check(service: &impl ReferencesServicePort) {
    use crate::domain::file_view::types::FileParts;
    use crate::domain::model::types::ReadIndexes;
    use ryo_language::{
        ByteSlice, Dictionaries as _, FileId, FrozenDictionary, NameText, SymbolTable as _,
        SymbolTableService, TextBytes,
    };
    attribute_spellings(service);
    qualified_paths(service);
    let (elements, mut symbols, source) = table_of(&crate::scripted_tree!(SourceFile {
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
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file,
    };
    let [prefix, suffix, attr_name, argument, qualified, empty] = ["a", "b", "x", "y", "a::b", ""]
        .map(|text| {
            SymbolTableService.intern_derived(&mut symbols, tree.source, NameText::from(text))
        });
    let pos = Position::from;
    assert_eq!(
        service.segments(&tree, pos(12)).collect::<Vec<_>>(),
        [prefix, suffix]
    );
    assert_eq!(service.name(&tree, &mut symbols, pos(12)), Some(qualified));
    assert_eq!(service.is_written_use(&tree, pos(13)), Usage::Skipped);
    assert_eq!(
        service.called(&tree, &mut symbols, pos(10)),
        Some(Called {
            callee: pos(11),
            target: qualified
        })
    );
    assert_eq!(
        service.attribute_target(&tree, &mut symbols, pos(1)),
        Some(attr_name)
    );
    assert_eq!(
        service.attribute_arguments(&tree, &mut symbols, pos(1)),
        empty
    );
    assert_eq!(service.passed(&tree, pos(23)), argument);
    assert_eq!(service.passed(&tree, pos(11)), Symbol::NO_SYMBOL);
    let mut words = ryo_language::testing::dictionaries::factory::new(QuietKit)
        .layer(&FrozenDictionary::default());
    let [attr, target, arg, blank] = ["x", "a::b", "y", ""].map(|text| {
        Symbol::from(u32::from(ryo_language::Dictionaries::intern(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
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
        expected_rows(attr, target, arg, blank);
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
    use ryo_language::{ByteSpan, FileId, Integer, NodeId, Offset};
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
                occurrence: node(5),
                owner,
                target: attr,
                file,
                span: span(2, 3),
            },
            ReferenceRow {
                occurrence: node(12),
                owner,
                target,
                file,
                span: span(4, 8),
            },
            ReferenceRow {
                occurrence: node(24),
                owner,
                target: arg,
                file,
                span: span(9, 10),
            },
        ],
        [StaticCallRow {
            occurrence: node(11),
            owner,
            target,
            file,
            span: span(4, 8),
        }],
        [CallArgumentRow {
            call: node(11),
            position: Integer::from(0),
            expression: node(23),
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
    use ryo_language::{ByteSlice, FileId, NameText, SymbolTable as _, SymbolTableService};
    let (elements, mut symbols, source) = table_of(&crate::scripted_tree!(SourceFile {
        Path {
            Path { PathSegment { NameRef { Ident("r#type") }, GenericArgList { Colon2("::"), LAngle("<"), Ident("B"), RAngle(">") } } },
            Colon2("::"), PathSegment { NameRef { Ident("r#match") } }
        },
        Path {
            Path { PathSegment { LAngle("<"), Ident("T"), AsKw(" as "), Ident("Tr"), RAngle(">") } },
            Colon2("::"), PathSegment { NameRef { Ident("x") } }
        }
    }));
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let [prefix, suffix, full, qualified] =
        ["r#type", "r#match", "r#type::r#match", "x"].map(|text| {
            SymbolTableService.intern_derived(&mut symbols, tree.source, NameText::from(text))
        });
    let first = Position::from(1);
    let second = Position::from(15);
    assert_eq!(
        service.segments(&tree, first).collect::<Vec<_>>(),
        [prefix, suffix]
    );
    assert_eq!(service.name(&tree, &mut symbols, first), Some(full));
    assert_eq!(
        service.segments(&tree, second).collect::<Vec<_>>(),
        [qualified]
    );
}

/// A reader can stop as soon as it has a match. The clock must close with the iterator.
fn early_drop() {
    use crate::domain::file_view::types::FileParts;
    use crate::domain::model::types::ReadIndexes;
    use crate::inbound::use_cases::walk::fixtures::CountingKit;
    use ryo_language::{
        ByteSlice, Dictionaries as _, ElementReadsService, FileId, FrozenDictionary, NodeId,
    };
    use std::sync::atomic::Ordering;
    let kit = CountingKit {
        point: Some("ryo_rust::domain::references::service::ReferenceWriter.reference_rows".into()),
        ..CountingKit::default()
    };
    let service = super::factory::new(
        kit.clone(),
        crate::fixtures::contracts::file_view(
            kit.clone(),
            ryo_language::testing::dictionaries::factory::new(kit.clone()),
            ElementReadsService,
        ),
        ElementReadsService,
        ryo_language::CellsService,
        ryo_language::NamesService,
        crate::domain::scopes::factory::new(QuietKit, ryo_language::CellsService),
    );
    let (elements, mut symbols, source) = table_of(&crate::scripted_tree!(SourceFile {
        Path { PathSegment { NameRef { Ident("one") } } }, Path { PathSegment { NameRef { Ident("two") } } }
    }));
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let mut words = ryo_language::testing::dictionaries::factory::new(QuietKit)
        .layer(&FrozenDictionary::default());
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
