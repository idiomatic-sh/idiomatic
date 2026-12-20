//! Bind syntactic literal validity independently of embedded AST publication.
use crate::domain::literal_expression_parsing::constants::CARRIER_OPEN;
use crate::domain::literal_expression_parsing::interface::{
    LiteralExpressionParsingProjectionServicePort as _, LiteralExpressionParsingServicePort,
};
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralAnswer, LiteralDialect, LiteralParseOutcome,
};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::types::RawFormatToken;
use crate::domain::syntax::types::Kind;
use crate::inbound::use_cases::walk::readers::ProjectionReader;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;
use ryo_language::Dictionary;
use ryo_language::LiteralExpressionParseRow;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TokenText;
use ryo_language::author::types::SyntaxCompleteness;

impl<
    L,
    W: LiteralExpressionParsingServicePort<Nodes = G>,
    G: NodeServicePort,
    T: LiteralFactsServicePort,
    Out,
> ProjectionReader<'_, (&L, &W, &G, &T), Out>
where
    L: LiteralExpressionOutboundPort,
{
    /// Writes `literal-expression-parse` rows for `file` into `rows`.
    pub(crate) fn fill_literal_expression_parse(
        &mut self,
        file: &mut PythonFile<'_>,
        words: &mut Dictionary,
    ) where
        Out: Rows<LiteralExpressionParseRow>,
    {
        let (port, writer, nodes, literals) = self.ports;
        let syntax = file.syntax;
        let memo = &mut file.model.words.get_mut().fixed;
        let carrier = &mut file.buffers.text;
        let tokens = &mut file.buffers.positions;
        tokens.0.clear();
        let outcomes = nodes
            .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
            .filter(|Numbered { node, .. }| matches!(node, AnyNodeRef::ExprStringLiteral(_)))
            .map(|Numbered { id, node }| {
                literals.string_tokens(&syntax, node, tokens);
                let outcome = if tokens.0.is_empty()
                    || tokens.0.iter().any(|token| {
                        let spelling = match writer.decoded(syntax.table, *token) {
                            TokenText::Decoded(text) => text,
                            TokenText::AsWritten => nodes.written(&syntax, *token),
                        };
                        matches!(
                        literals.raw_body(RawFormatToken(<&str>::from(spelling))),
                        crate::domain::literal_facts::types::RawFormatBodyMatch::NotOrdinaryString
                    )
                    }) {
                    LiteralParseOutcome::Unavailable
                } else if syntax.completeness.syntax != SyntaxCompleteness::Incomplete
                    && let AnyNodeRef::ExprStringLiteral(literal) = node
                    && <&str>::from(syntax.text)
                        .get(literal.range().start().to_usize()..literal.range().end().to_usize())
                        .is_some()
                {
                    port.parse_in_place(literal, syntax.text)
                } else {
                    carrier.0.clear();
                    carrier.0.push_str(CARRIER_OPEN);
                    for token in &tokens.0 {
                        carrier.0.push_str(<&str>::from(
                            match writer.decoded(syntax.table, *token) {
                                TokenText::Decoded(text) => text,
                                TokenText::AsWritten => nodes.written(&syntax, *token),
                            },
                        ));
                        carrier.0.push('\n');
                    }
                    carrier.0.push(')');
                    port.parse(
                        CarrierInput(&carrier.0),
                        LiteralDialect::PythonStringAnnotation,
                    )
                };
                LiteralAnswer { id, outcome }
            });
        W::Projection::from((writer, &mut *self.rows)).parse_rows(&syntax, outcomes, words, memo);
    }
}
