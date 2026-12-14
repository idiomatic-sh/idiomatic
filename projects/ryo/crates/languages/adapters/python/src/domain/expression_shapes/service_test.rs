//! Unit tests for the `expression_shapes` service.

use super::interface::ExpressionShapes as _;
use super::interface::ExpressionShapesServicePort;
use super::service::ExpressionShapesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::tokens::types::Token;

type Input = Token;
type Value = Option<Token>;
type Failure = ();

/// Case rows checking significant vs non-significant expression tokens.
const CASES: &[Case<Input, Value, Failure>] = &[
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
    ExpressionShapesService.significant(token)
}

/// Check the worker projection on a single string expression.
fn check(service: &impl ExpressionShapesServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let id = crate::fixtures::syntax_files::literal_id(file);

        let mut rows = crate::fixtures::contracts::Projected::default();
        let classes = vec![Some(id); file.nodes.len()];
        service.expression_shape_rows(file, &classes, &mut rows);
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].shape, rows.rows[0].id);
        assert_eq!(
            rows.rows[0].id,
            crate::fixtures::contracts::node(u32::from(id))
        );
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    crate::fixtures::contracts::projection_point::<ryo_language::ExpressionShape>(
        "ryo_python::domain::expression_shapes::service::ExpressionShapeWriter.expression_shape_rows",
        "expression_shape",
        ryo_language::FillExtent::Asked,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/expression_shape/input.py"),
        )],
    );
    check(&super::factory::new(
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
