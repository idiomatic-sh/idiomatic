//! Unit tests for the `expression_types` service.

use super::interface::ExpressionTypesServicePort;
use super::types::{BasicType, Resolution};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::type_facts::interface::TypeFacts as _;
use crate::fixtures::contracts::Projected;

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

/// Exercise the same type algebra the file pass applies to branches and operators.
fn subject(ask: Input) -> Value {
    let types = crate::domain::type_facts::service::TypeFactsService::new(
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    );
    match ask {
        Ask::Union(left, right) => types.union(left, right),
        Ask::Binary(op, left, right) => types.binary(op, &left, &right),
    }
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> Projected<ryo_language::ExpressionTypeRow> {
    use crate::fixtures::contracts::{node, symbol};
    use ryo_language::{ByteSpan, FileId, Offset};
    let occurrence = node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = crate::fixtures::contracts::projection_words();
    Projected {
        rows: vec![ryo_language::ExpressionTypeRow {
            id: occurrence,
            resolution: symbol(&mut vocabulary, "unknown"),
            type_: symbol(&mut vocabulary, ""),
            file: file_id,
            span,
        }],
        partial: 0,
    }
}

/// Check the worker projection on a single string expression.
fn check(service: &impl ExpressionTypesServicePort) {
    use crate::fixtures::syntax_files::{SyntaxFixture, literal_id};
    let expected = expected_projection();
    let source = crate::fixtures::syntax_files::PERCENT_LITERAL;
    let parsed = ruff_python_parser::parse_unchecked(
        source,
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python),
    );
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        )),
    );
    let file = fixture.file();
    let id = literal_id(&file);

    let mut words = crate::fixtures::contracts::projection_words();
    let mut memo = crate::domain::model_names::types::FixedWords::default();
    let key =
        ryo_language::CellWord::from(u64::from(crate::fixtures::contracts::node(u32::from(id))));

    let types = vec![Resolution::Unknown; file.nodes.len()];

    let mut single = Projected::default();
    assert_ne!(single, expected);
    service.type_rows(
        &file,
        &mut words,
        &mut memo,
        id,
        &Resolution::Unknown,
        &mut single,
    );
    assert_eq!(single, expected);

    let mut keyed = Projected::default();
    assert_ne!(keyed, expected);
    service.keyed_types(&file, key, &types, &mut words, &mut memo, &mut keyed);
    assert_eq!(keyed, expected);

    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    service.expression_type_rows(&file, &types, &mut words, &mut memo, &mut emitted);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries(service: &impl ExpressionTypesServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();
        let id = crate::fixtures::syntax_files::literal_id(file);

        let mut rows = Projected::default();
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
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
