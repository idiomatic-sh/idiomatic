//! The `scopes` service's cases, on trees written by hand: each answers what the service said, in full.
use super::types::EnclosingFunction;
use super::types::Namelessness;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;

use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::{script, trees};
use ryo_language::FileId;
use ryo_language::Position;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::types::ByteSlice;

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
        script::table_of(&trees::tree_of(source).expect("a tree is written for the source"));
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let first = |wanted: Kind| -> Result<Position, Failure> {
        ElementReads::positions(
            &ryo_language::author::concepts::element_reads::factory::new(QuietKit),
            tree.elements,
        )
        .find(|at| crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at) == wanted)
        .ok_or(())
    };
    let scopes = crate::fixtures::contracts::scopes(QuietKit);
    Ok(match question {
        Question::Enclosing(of) => match scopes.enclosing_function(&tree, first(of)?) {
            EnclosingFunction::Enclosed(function) => Answer::Enclosed(u32::from(function)),
            EnclosingFunction::TopLevel => Answer::Free,
        },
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
    let (elements, _, _) = script::table_of(&trees::tree_of(source).expect("parse named function"));
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(2_u32),
    };
    let function = Position::from(1_u32);
    assert_eq!(
        service.enclosing_function(&tree, function),
        EnclosingFunction::TopLevel
    );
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
    check(&crate::fixtures::contracts::scopes(QuietKit));

    cases::run(CASES, Word::Succeeds, subject);
}
