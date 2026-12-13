//! Unit cases for `FieldPlacingService`.

use super::interface::{FieldPlacing as _, FindOperators as _};
use super::service::FieldPlacingService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, Returning, Setting};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Offset};

/// Scenarios exercising `FieldPlacingService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// A block comment and closing parenthesis separate the operand from the operator.
    Operator,
    /// Decorators are `Aside` while identifiers are `Placed`.
    Settings,
    /// Functions return while identifiers hold.
    Returning,
    /// `by_kind` falls back to `otherwise`.
    ByKindFallback,
}

type Input = Scenario;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("operator_skips_comment_and_parenthesis"),
        word: Word::Succeeds,
        input: || Scenario::Operator,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("setting_distinguishes_aside_and_placed"),
        word: Word::Succeeds,
        input: || Scenario::Settings,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("returning_distinguishes_functions_from_other_nodes"),
        word: Word::Succeeds,
        input: || Scenario::Returning,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("by_kind_returns_otherwise_when_unmatched"),
        word: Word::Succeeds,
        input: || Scenario::ByKindFallback,
        expect: Expect::Value(true),
    },
];

fn subject(scenario: Scenario) -> bool {
    match scenario {
        Scenario::Operator => {
            let kinds = [
                Kind::Token(Token::Punctuator),
                Kind::Node(Node::Identifier),
                Kind::Token(Token::Punctuator),
                Kind::Token(Token::Block),
                Kind::Token(Token::Punctuator),
                Kind::Node(Node::Identifier),
            ];
            let starts = [0_u32, 1, 2, 3, 8, 9].map(Offset::from);
            let ends = [1_u32, 2, 3, 8, 9, 10].map(Offset::from);
            let family = ChildFamily {
                holder: Node::BinaryExpression,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("(x)/*c*/+y"),
            };
            super::types::OperatorFinder {
                instruments: crate::fixtures::contract::QuietKit,
            }
            .operator_of(&family)
                == Some(ChildIndex(4))
        }

        Scenario::Settings => {
            FieldPlacingService.setting(Kind::Node(Node::Decorator)) == Setting::Aside
                && FieldPlacingService.setting(Kind::Node(Node::Identifier)) == Setting::Placed
        }
        Scenario::Returning => {
            FieldPlacingService.returning(Node::ArrowFunctionExpression) == Returning::Returns
                && FieldPlacingService.returning(Node::VariableDeclarator) == Returning::Holds
        }
        Scenario::ByKindFallback => {
            FieldPlacingService.by_kind(Kind::Node(Node::Literal), &[], Field::Body) == Field::Body
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
