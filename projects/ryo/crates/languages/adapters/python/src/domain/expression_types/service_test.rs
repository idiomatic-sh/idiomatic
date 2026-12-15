//! Unit tests for the `expression_types` service.
use super::interface::ExpressionTypesServicePort;
use super::types::{BasicType, Resolution};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_names::types::FixedWords;
use crate::domain::nodes::types::Node;
use crate::domain::type_facts::interface::TypeFactsServicePort as _;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Projected, symbol};
use crate::fixtures::syntax_files::SyntaxFixture;
use crate::fixtures::{contracts, syntax_files};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::{
    ByteSpan, CellWord, ExpressionType, ExpressionTypeRow, FileId, FileTrees, FillExtent, Offset,
};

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
    let types =
        crate::domain::type_facts::factory::new(crate::domain::node::factory::new(), QuietKit);
    match ask {
        Ask::Union(left, right) => types.union(left, right),
        Ask::Binary(op, left, right) => types.binary(op, &left, &right),
    }
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> Projected<ExpressionTypeRow> {
    let occurrence = contracts::node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = contracts::projection_words();
    Projected {
        rows: vec![ExpressionTypeRow {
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
    let expected = expected_projection();
    let source = syntax_files::PERCENT_LITERAL;
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
    );
    let file = fixture.file();
    let id = syntax_files::literal_id(&file);

    let mut words = contracts::projection_words();
    let mut memo = FixedWords::default();
    let key = CellWord::from(u64::from(contracts::node(u32::from(id))));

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
    syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = contracts::projection_words();
        let mut memo = FixedWords::default();
        let id = syntax_files::literal_id(file);

        let mut rows = Projected::default();
        let types = vec![Resolution::Unknown; file.nodes.len()];
        service.expression_type_rows(file, &types, &mut words, &mut memo, &mut rows);
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].id, contracts::node(u32::from(id)));
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    contracts::projection_point::<ExpressionType>(
        "ryo_python::domain::expression_types::service::ExpressionTypeWriter.expression_type_rows",
        "expression_type",
        FillExtent::Asked,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/expression_type/input.py"),
        )],
    );
    check(&super::factory::new(
        contracts::spelling(),
        crate::domain::node::factory::new(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
