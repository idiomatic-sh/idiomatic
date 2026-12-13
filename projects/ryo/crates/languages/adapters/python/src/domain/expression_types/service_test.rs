//! Unit tests for the `expression_types` service.

use super::interface::ExpressionTypes as _;
use super::types::{BasicType, Resolution};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;

/// Query for union or binary operator type inference.
#[derive(Clone, Debug)]
enum Ask {
    /// Union of two branch resolutions.
    Union(Resolution, Resolution),
    /// Binary operation over two resolutions.
    Binary(Node, Resolution, Resolution),
}

type Input = Ask;
type Value = Resolution;
type Failure = ();

/// Case rows checking subtype union widening and binary operator typing.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("int_and_float_union_widens_to_float"),
        word: Word::Succeeds,
        input: || {
            Ask::Union(
                Resolution::Atom(BasicType::Integer),
                Resolution::Atom(BasicType::Float),
            )
        },
        expect: Expect::Value(Resolution::Atom(BasicType::Float)),
    },
    Case {
        name: CaseName("int_div_int_yields_float"),
        word: Word::Succeeds,
        input: || {
            Ask::Binary(
                Node::Div,
                Resolution::Atom(BasicType::Integer),
                Resolution::Atom(BasicType::Integer),
            )
        },
        expect: Expect::Value(Resolution::Atom(BasicType::Float)),
    },
    Case {
        name: CaseName("string_times_int_yields_string"),
        word: Word::Succeeds,
        input: || {
            Ask::Binary(
                Node::Mult,
                Resolution::Atom(BasicType::String),
                Resolution::Atom(BasicType::Integer),
            )
        },
        expect: Expect::Value(Resolution::Atom(BasicType::String)),
    },
    Case {
        name: CaseName("string_plus_int_is_type_error"),
        word: Word::Succeeds,
        input: || {
            Ask::Binary(
                Node::Add,
                Resolution::Atom(BasicType::String),
                Resolution::Atom(BasicType::Integer),
            )
        },
        expect: Expect::Value(Resolution::TypeError),
    },
];

/// Runs union or binary type inference through `ExpressionTypesService`.
fn subject(ask: Input) -> Value {
    match ask {
        Ask::Union(left, right) => {
            crate::type_rows(crate::fixtures::contract::QuietKit).union(left, right)
        }
        Ask::Binary(op, left, right) => {
            crate::type_rows(crate::fixtures::contract::QuietKit).binary(op, &left, &right)
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
