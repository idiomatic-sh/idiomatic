//! The `scopes` service's cases, on trees written by hand: each answers what the service said, in full.

use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::scopes::interface::ReadScopes as _;
use ryo_language::{Position, Tree};

use super::types::Namelessness;
use crate::cases::{Case, CaseName, Expect, Word, run};

use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;

/// What a row asks of the first element of a kind.
#[derive(Clone, Copy)]
enum Question {
    /// The kind of the function that encloses it.
    Enclosing(Kind),
    /// The same query using a syntax reader that detaches each element.
    Detached(Kind),
    /// Whether it is a function that writes no name.
    Nameless(Kind),
}

/// The source, and what is asked of it.
type Input = (&'static str, Question);

/// What the service answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// The enclosing function starts at this place of the table.
    Enclosed(u32),
    /// Nothing encloses it.
    Free,
    /// Whether a function writes no name.
    Namelessness(Namelessness),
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
    let first = |wanted: Kind| -> Result<Position, Failure> {
        ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
            .find(|at| {
                crate::rust_syntax(crate::fixtures::contract::QuietKit).kind(&tree, *at) == wanted
            })
            .ok_or(())
    };
    Ok(match question {
        Question::Enclosing(of) => crate::build_walk(crate::fixtures::contract::QuietKit)
            .ports
            .files
            .writers
            .scopes
            .enclosing_function(&tree, first(of)?)
            .map_or(Answer::Free, |function| {
                Answer::Enclosed(u32::from(function))
            }),
        Question::Detached(of) => {
            use crate::fixtures::{contract::QuietKit, detached::Detached};
            let syntax = crate::domain::rust_syntax::service::RustSyntaxService::new(
                Detached(ryo_language::ElementReadsService),
                ryo_language::NamesService,
                ryo_language::SymbolTableService,
                ryo_language::CellsService,
                QuietKit,
            );
            let reader = crate::domain::file_view::types::TreeReaderParts {
                elements: ryo_language::ElementReadsService,
                syntax,
            };
            let worker = crate::build_files(
                reader,
                QuietKit,
                crate::domain::refinements::service::RefinementsService::new(QuietKit),
            );
            worker
                .writers
                .scopes
                .enclosing_function(&tree, first(of)?)
                .map_or(Answer::Free, |function| {
                    Answer::Enclosed(u32::from(function))
                })
        }
        Question::Nameless(of) => Answer::Namelessness(
            crate::build_walk(crate::fixtures::contract::QuietKit)
                .ports
                .files
                .writers
                .scopes
                .is_nameless_function(&tree, first(of)?),
        ),
    })
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_statement_is_enclosed_by_its_function"),
        word: Word::Succeeds,
        input: || {
            (
                "fn f() { let x = 1; }",
                Question::Enclosing(Kind::Node(Node::LetStmt)),
            )
        },
        expect: Expect::Value(Answer::Enclosed(1)),
    },
    Case {
        name: CaseName("detached_syntax_removes_the_statements_enclosing_function"),
        word: Word::Succeeds,
        input: || {
            (
                "fn f() { let x = 1; }",
                Question::Detached(Kind::Node(Node::LetStmt)),
            )
        },
        expect: Expect::Value(Answer::Free),
    },
    Case {
        name: CaseName("a_function_is_not_enclosed_by_itself"),
        word: Word::Succeeds,
        input: || ("fn f() {}", Question::Enclosing(Kind::Node(Node::Fn))),
        expect: Expect::Value(Answer::Free),
    },
    Case {
        name: CaseName("a_function_with_a_name_is_not_nameless"),
        word: Word::Succeeds,
        input: || ("fn f() {}", Question::Nameless(Kind::Node(Node::Fn))),
        expect: Expect::Value(Answer::Namelessness(Namelessness::Named)),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
