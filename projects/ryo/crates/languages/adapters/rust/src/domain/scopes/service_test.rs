//! The `scopes` service's cases, on trees written by hand: each answers what the service said, in full.

use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;

use ryo_language::{Position, Tree};

use super::types::Namelessness;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kind;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;

/// What a row asks of the first element of a kind.
#[derive(Clone, Copy)]
enum Question {
    /// The kind of the function that encloses it.
    Enclosing(Kind),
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
            .find(|at| kind(&tree, *at) == wanted)
            .ok_or(())
    };
    let scopes = super::factory::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::CellsService,
    );
    Ok(match question {
        Question::Enclosing(of) => scopes
            .enclosing_function(&tree, first(of)?)
            .map_or(Answer::Free, |function| {
                Answer::Enclosed(u32::from(function))
            }),
        Question::Nameless(of) => {
            Answer::Namelessness(scopes.is_nameless_function(&tree, first(of)?))
        }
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

/// A named top-level function belongs to the file and does not enclose itself.
fn check(service: &impl ScopesServicePort) {
    let source = "fn f() {}";
    let (elements, _, _) = table_of(&tree_of(source).expect("parse named function"));
    let tree = Tree {
        elements: &elements,
        source: ryo_language::ByteSlice::from(source.as_bytes()),
        file: ryo_language::FileId::from(2_u32),
    };
    let function = Position::from(1_u32);
    assert_eq!(service.enclosing_function(&tree, function), None);
    assert_eq!(
        service.enclosing_scope(&tree, function),
        Position::from(0_u32)
    );
    assert_eq!(
        service.owner(&tree, function),
        ryo_language::NodeId::from(0x2_0000_0000_u64)
    );
    assert_eq!(
        service.is_nameless_function(&tree, function),
        Namelessness::Named
    );
}
#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::CellsService,
    ));

    run(CASES, Word::Succeeds, subject);
}
