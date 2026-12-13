//! Tests for `SiblingsService`.

use super::interface::Siblings as _;
use super::service::SiblingsService;
use super::types::{Match, Triviality, WantedSibling};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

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
    let service = SiblingsService::new(crate::fixtures::contract::QuietKit);
    (service.triviality(kind), service.matching(wanted, kind))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
