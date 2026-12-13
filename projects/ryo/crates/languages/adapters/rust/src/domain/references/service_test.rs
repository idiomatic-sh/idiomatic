//! The `references` service's cases, on trees written by hand: each answers what the service said, in full.

use crate::domain::nodes::types::Node;
use crate::domain::references::interface::ReadReferences as _;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use ryo_language::{Position, Tree};

use super::types::{Singleness, Usage};
use crate::cases::{Case, CaseName, Expect, Word, run};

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
    Singleness(Singleness),
    /// Whether it is a use of a name.
    Usage(Usage),
}
type Value = Answer;
type Failure = ();

fn subject((source, question): Input) -> Result<Value, Failure> {
    let (elements, _symbols, _) =
        table_of(&tree_of(source).expect("a tree is written for the source"));
    let tree = Tree {
        elements: &elements,
        source: ryo_language::ByteSlice::from(source.as_bytes()),
        file: ryo_language::FileId::from(0),
    };
    let path: Position =
        ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
            .find(|at| {
                crate::rust_syntax(crate::fixtures::contract::QuietKit).kind(&tree, *at)
                    == Kind::Node(Node::Path)
            })
            .ok_or(())?;
    Ok(match question {
        Question::Single => Answer::Singleness(
            crate::build_walk(crate::fixtures::contract::QuietKit)
                .ports
                .files
                .writers
                .references
                .is_single(&tree, path),
        ),
        Question::Written => Answer::Usage(
            crate::build_walk(crate::fixtures::contract::QuietKit)
                .ports
                .files
                .writers
                .references
                .is_written_use(&tree, path),
        ),
    })
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_path_of_one_name_is_single"),
        word: Word::Succeeds,
        input: || ("fn f() { g(); }", Question::Single),
        expect: Expect::Value(Answer::Singleness(Singleness::Single)),
    },
    Case {
        name: CaseName("a_path_of_two_names_is_not_single"),
        word: Word::Succeeds,
        input: || ("fn f() { a::g(); }", Question::Single),
        expect: Expect::Value(Answer::Singleness(Singleness::Several)),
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
    run(CASES, Word::Succeeds, subject);
    attribute_spellings();
}

fn attribute_spellings() {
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
    let attributes = ElementReadsService.positions(&elements).filter(|at| {
        crate::rust_syntax(crate::fixtures::contract::QuietKit).kind(&tree, *at)
            == Kind::Node(Node::Attr)
    });
    let arguments = attributes
        .map(|at| {
            crate::build_walk(crate::fixtures::contract::QuietKit)
                .ports
                .files
                .writers
                .references
                .attribute_arguments(&tree, &mut symbols, at)
        })
        .collect::<Vec<_>>();
    // A path-only attribute uses the canonical empty symbol.
    let empty = SymbolTableService.intern_derived(
        &mut symbols,
        tree.source,
        ryo_language::NameText::from(""),
    );
    assert_eq!(arguments.first(), Some(&empty));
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
