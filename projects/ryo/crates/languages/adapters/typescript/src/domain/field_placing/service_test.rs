//! Unit cases for `FieldPlacingService`.
use super::interface::FieldPlacingServicePort;
use super::types::OperatorChild;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fields::types::{
    ChildFamily, ChildIndex, Field, KindRole, Lastness, Marker, MarkerRole, Ordinal, Precedence,
    Returning, Setting, Sharing, Standing,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use ryo_language::Offset;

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

fn subject(service: &impl FieldPlacingServicePort, scenario: Scenario) -> bool {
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
            service.operator_of(&family) == OperatorChild::Present(ChildIndex(4))
        }

        Scenario::Settings => {
            service.setting(Kind::Node(Node::Decorator)) == Setting::Aside
                && service.setting(Kind::Node(Node::Identifier)) == Setting::Placed
        }
        Scenario::Returning => {
            service.returning(Node::ArrowFunctionExpression) == Returning::Returns
                && service.returning(Node::VariableDeclarator) == Returning::Holds
        }
        Scenario::ByKindFallback => {
            service.by_kind(Kind::Node(Node::Literal), &[], Field::Body) == Field::Body
        }
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    let service = super::factory::new(QuietKit);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Verify the worker's classification against explicit grammar roles.
fn check(service: &impl FieldPlacingServicePort) {
    let kinds = [
        Kind::Node(Node::Identifier),
        Kind::Token(Token::Punctuator),
        Kind::Node(Node::Literal),
    ];
    let family = ChildFamily {
        holder: Node::BinaryExpression,
        kinds: &kinds,
        starts: &[0_u32, 1, 2].map(Offset::from),
        ends: &[1_u32, 2, 3].map(Offset::from),
        source: NameText::from("x+1"),
    };
    let right = ChildIndex(2);
    let roles = [Field::Left, Field::Right];
    let literal = KindRole {
        node: Node::Literal,
        field: Field::Right,
    };
    let plus = MarkerRole {
        marker: Marker("+"),
        field: Field::Right,
    };
    assert_eq!(service.setting(Kind::Node(Node::Decorator)), Setting::Aside);
    assert_eq!(
        service.place(&family, right),
        Standing {
            ordinal: Ordinal(1),
            lastness: Lastness::Last
        }
    );
    assert_eq!(service.placed_nth(&family, right, &roles), Field::Right);
    assert_eq!(
        service.after(&family, right, Marker("+")),
        Precedence::Preceded
    );
    assert_eq!(
        service.count_before(&family, right, Marker("+")),
        Ordinal(1)
    );
    assert_eq!(service.sharing(&family, right), Sharing::Apart);
    assert_eq!(service.nth(&roles, Ordinal(3)), Field::Right);
    assert_eq!(
        service.returning(Node::FunctionDeclaration),
        Returning::Returns
    );
    assert_eq!(service.kinded(Node::Literal, Field::Right), literal);
    assert_eq!(service.marked(Marker("+"), Field::Right), plus);
    assert_eq!(
        service.by_kind(kinds[2], &[literal], Field::None),
        Field::Right
    );
    assert_eq!(
        service.by_marker(&family, right, &[plus], Field::None),
        Field::Right
    );
    assert_eq!(
        service.operator_of(&family),
        OperatorChild::Present(ChildIndex(1))
    );
}
