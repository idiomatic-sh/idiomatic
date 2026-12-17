//! Check both entry points against the same independent answers.
use super::super::interface::LiteralExpressionOutboundPort;
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use ruff_python_ast::Expr;
use ryo_language::NameText;

/// A valid string can still contain a malformed annotation.
pub(crate) fn check(adapter: &impl LiteralExpressionOutboundPort) {
    for (source, expected) in [
        ("''", LiteralParseOutcome::Malformed),
        ("'list[int]'", LiteralParseOutcome::Parsed),
        ("'list['", LiteralParseOutcome::Malformed),
    ] {
        assert_eq!(
            adapter.parse(CarrierInput(source), LiteralDialect::PythonStringAnnotation),
            expected
        );
        let wrapped = format!("({source})");
        let parsed = ruff_python_parser::parse_expression(&wrapped).expect("valid string literal");
        let Expr::StringLiteral(literal) = parsed.expr() else {
            panic!("fixture must be a string");
        };
        assert_eq!(
            adapter.parse_in_place(literal, NameText::from(wrapped.as_str())),
            expected
        );
    }
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
