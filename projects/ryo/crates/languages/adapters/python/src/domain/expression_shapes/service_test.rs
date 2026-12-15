//! Unit tests for the `expression_shapes` service.
use super::interface::ExpressionShapesServicePort;
use super::types::ShapeMember;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::shape_facts::interface::ShapeFacts as _;
use crate::domain::shape_facts::service::ShapeFactsService;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::Projected;
use crate::fixtures::syntax_files::SyntaxFixture;
use crate::fixtures::{contracts, syntax_files};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::{
    ByteSpan, CellWord, ExpressionShape, ExpressionShapeRow, FileId, FileTrees, FillExtent, Offset,
};

type Input = Token;
type Value = Option<Token>;
type Failure = ();

/// Case rows checking significant vs non-significant expression tokens.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("name_is_significant"),
        word: Word::Succeeds,
        input: || Token::Name,
        expect: Expect::Value(Some(Token::Name)),
    },
    Case {
        name: CaseName("plus_operator_is_significant"),
        word: Word::Succeeds,
        input: || Token::Plus,
        expect: Expect::Value(Some(Token::Plus)),
    },
    Case {
        name: CaseName("left_paren_is_ignored"),
        word: Word::Succeeds,
        input: || Token::Lpar,
        expect: Expect::Value(None),
    },
    Case {
        name: CaseName("comment_is_ignored"),
        word: Word::Succeeds,
        input: || Token::Comment,
        expect: Expect::Value(None),
    },
];

/// Classifies whether `token` contributes to structural expression shape.
fn subject(token: Input) -> Value {
    ShapeFactsService::new(
        FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit)).clone(),
        contracts::spelling(),
        crate::domain::node::factory::new(),
        QuietKit,
    )
    .shape_token(token)
    .map(|significant| significant.0)
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> Projected<ExpressionShapeRow> {
    let occurrence = contracts::node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let row = ExpressionShapeRow {
        id: occurrence,
        shape: occurrence,
        file: file_id,
        span,
    };
    Projected {
        rows: vec![row],
        partial: 0,
    }
}

/// Check the worker projection on a single string expression.
fn check(service: &impl ExpressionShapesServicePort) {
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

    let key = CellWord::from(u64::from(contracts::node(u32::from(id))));

    let classes = vec![Some(id); file.nodes.len()];
    let member = ShapeMember { id, class: id };

    assert_eq!(service.shape_row(&file, member), Some(expected.rows[0]));
    assert_eq!(
        service.keyed_shape(&file, key, &classes),
        Some(expected.rows[0])
    );

    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    service.expression_shape_rows(&file, &classes, &mut emitted);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries(service: &impl ExpressionShapesServicePort) {
    syntax_files::with_file("'value'\n", &mut |file| {
        let id = syntax_files::literal_id(file);

        let mut rows = Projected::default();
        let classes = vec![Some(id); file.nodes.len()];
        service.expression_shape_rows(file, &classes, &mut rows);
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].shape, rows.rows[0].id);
        assert_eq!(rows.rows[0].id, contracts::node(u32::from(id)));
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    contracts::projection_point::<ExpressionShape>(
        "ryo_python::domain::expression_shapes::service::ExpressionShapeWriter.expression_shape_rows",
        "expression_shape",
        FillExtent::Asked,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/expression_shape/input.py"),
        )],
    );
    check(&super::factory::new(
        crate::domain::node::factory::new(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
