//! Call the pinned Ruff string-annotation parser without retaining its AST.
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use ruff_python_ast::{Expr, ExprStringLiteral};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;

/// The parser used by the Python relation's static composition.
#[derive(Debug)]
pub(super) struct LiteralExpressionRuffStringAnnotationAdapter<I> {
    /// Kit selected by the provider composition root.
    instruments: I,
}

impl<I> LiteralExpressionRuffStringAnnotationAdapter<I> {
    /// Bind the inputs for the lifetime of this worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> LiteralExpressionOutboundPort
    for LiteralExpressionRuffStringAnnotationAdapter<I>
{
    fn parse(&self, carrier: CarrierInput<'_>, dialect: LiteralDialect) -> LiteralParseOutcome {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralExpressionRuffStringAnnotationAdapter.parse)
            )),
            || {
                match dialect {
                    LiteralDialect::PythonStringAnnotation => {}
                }
                let Ok(parsed) = ruff_python_parser::parse_expression(carrier.0) else {
                    return LiteralParseOutcome::Unavailable;
                };
                let Expr::StringLiteral(literal) = parsed.expr() else {
                    return LiteralParseOutcome::Unavailable;
                };
                if ruff_python_parser::typing::parse_type_annotation(literal, carrier.0).is_ok() {
                    LiteralParseOutcome::Parsed
                } else {
                    LiteralParseOutcome::Malformed
                }
            },
        )
    }

    fn parse_in_place(
        &self,
        literal: &ExprStringLiteral,
        source: NameText<'_>,
    ) -> LiteralParseOutcome {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralExpressionRuffStringAnnotationAdapter.parse_in_place)
            )),
            || {
                if ruff_python_parser::typing::parse_type_annotation(literal, <&str>::from(source))
                    .is_ok()
                {
                    LiteralParseOutcome::Parsed
                } else {
                    LiteralParseOutcome::Malformed
                }
            },
        )
    }
}
