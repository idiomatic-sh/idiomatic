//! Unit tests for the `expression_types` service.

use super::interface::ExpressionTypes as _;
use super::interface::ExpressionTypesServicePort;
use super::service::ExpressionTypesService;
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
        Ask::Union(left, right) => ExpressionTypesService.union(left, right),
        Ask::Binary(op, left, right) => ExpressionTypesService.binary(op, &left, &right),
    }
}

/// Check the worker projection on a single string expression.
fn check(service: &impl ExpressionTypesServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();
        let id = crate::fixtures::syntax_files::literal_id(file);

        let mut rows = crate::fixtures::contracts::Projected::default();
        let types = vec![Resolution::Unknown; file.nodes.len()];
        service.expression_type_rows(file, &types, &mut words, &mut memo, &mut rows);
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(
            rows.rows[0].id,
            crate::fixtures::contracts::node(u32::from(id))
        );
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    crate::fixtures::contracts::projection_point::<ryo_language::ExpressionType>(
        "ryo_python::domain::expression_types::service::ExpressionTypeWriter.expression_type_rows",
        "expression_type",
        ryo_language::FillExtent::Asked,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/expression_type/input.py"),
        )],
    );
    check(&super::factory::new(
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
