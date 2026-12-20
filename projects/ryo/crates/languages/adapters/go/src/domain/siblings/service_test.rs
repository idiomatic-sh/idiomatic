//! Tests for `SiblingsService`.

use super::interface::SiblingsServicePort;
use super::types::{DeclarationPart, Match, Standing, Triviality, WantedSibling};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::Count;
type Input = (WantedSibling, Kind);
type Value = (Triviality, Match);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("comment_is_trivia_and_not_a_node"),
        word: Word::Succeeds,
        input: || (WantedSibling::Node, Kind::Token(Token::Comment)),
        expect: Expect::Value((Triviality::Trivia, Match::Other)),
    },
    Case {
        name: CaseName("define_token_matches_assigning"),
        word: Word::Succeeds,
        input: || (WantedSibling::Assigning, Kind::Token(Token::Define)),
        expect: Expect::Value((Triviality::Significant, Match::Wanted)),
    },
    Case {
        name: CaseName("whitespace_is_trivia"),
        word: Word::Succeeds,
        input: || {
            (
                WantedSibling::NodeOf(Node::Ident),
                Kind::Extra(Extra::Whitespace),
            )
        },
        expect: Expect::Value((Triviality::Trivia, Match::Other)),
    },
];

fn subject((wanted, kind): Input) -> Value {
    let service = super::factory::new(QuietKit);
    (service.triviality(kind), service.matching(wanted, kind))
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl SiblingsServicePort) {
    let source = b"package p\nvar a, /* comment */ b int\nfunc f() {}\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, i| reading::position(&tree, Kind::Node(kind), i);
    let first = node(Node::Ident, 1);
    let second = node(Node::Ident, 2);
    let int = node(Node::Ident, 3);
    let comma = reading::position(&tree, Kind::Token(Token::Comma), 0);
    assert_eq!(
        service.triviality(Kind::Token(Token::Comment)),
        Triviality::Trivia
    );
    assert_eq!(
        service.matching(WantedSibling::Node, Kind::Node(Node::Ident)),
        Match::Wanted
    );
    assert_eq!(
        service.siblings(&tree, second).collect::<Vec<_>>(),
        [first, comma, second, int]
    );
    assert_eq!(
        service.before(&tree, second, WantedSibling::Node),
        Count::from(1_usize)
    );
    assert_eq!(
        service.among(&tree, second, WantedSibling::Node),
        Count::from(3_usize)
    );
    assert_eq!(service.nodes_after(&tree, second), Count::from(1_usize));
    assert_eq!(
        service.previous(&tree, second),
        super::types::PreviousSibling::Present(Kind::Token(Token::Comma))
    );
    assert_eq!(service.first(&tree, first), Standing::Edge);
    assert_eq!(service.last(&tree, int), Standing::Edge);
    assert_eq!(
        service.opening(&tree, node(Node::FieldList, 0)),
        super::types::OpeningToken::Present(Token::Lparen)
    );
    assert_eq!(service.name_or_type(&tree, second), DeclarationPart::Name);
    assert_eq!(service.name_or_type(&tree, int), DeclarationPart::Type);
}
