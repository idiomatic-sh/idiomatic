//! Bind syntactic literal validity independently of embedded AST publication.

use super::super::LiteralRows;
use crate::domain::literal_expression_parsing::constants::CARRIER_OPEN;
use crate::domain::literal_expression_parsing::interface::WriteLiteralExpressionParsing;
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralAnswer, LiteralDialect, LiteralParseOutcome,
};
use crate::domain::literal_facts::interface::LiteralFacts;

use crate::domain::node_projection::interface::{NodeWords, SemanticNodes};
use crate::domain::raw_format::interface::RawFormat;
use crate::domain::relations::types::PythonFile;

use crate::domain::model::types::TextBuffer;

use crate::domain::node_projection::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;

use crate::domain::raw_format::types::RawFormatToken;
use crate::domain::syntax::types::Kind;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;

/// Fills `literal-expression-parse` rows through an injected `LiteralExpressionOutboundPort`.
pub(crate) struct LiteralExpressionReader<L, W, T, R, P> {
    /// Syntax projections for the provider.
    nodes: R,
    /// Selected literal token reader.
    literals: std::sync::Arc<T>,
    /// Whole-file writer for the streamed parse outcomes.
    writer: W,
    /// Shared string-token grammar.
    policy: std::sync::Arc<P>,
    /// Injected string-annotation parser port.
    port: L,
}

impl<
    R: SemanticNodes + NodeWords,
    L,
    T: LiteralFacts,
    W: WriteLiteralExpressionParsing,
    P: RawFormat,
> LiteralExpressionReader<L, W, T, R, P>
where
    L: LiteralExpressionOutboundPort,
{
    /// Bind the injected grammar and worker at provider construction.
    pub(crate) fn new(
        nodes: R,
        literals: std::sync::Arc<T>,
        port: L,
        writer: W,
        policy: std::sync::Arc<P>,
    ) -> Self {
        Self {
            nodes,
            literals,
            writer,
            policy,
            port,
        }
    }

    /// Evaluates whether the string literal at `node` parses as a Python type annotation expression.
    fn parsed_as_annotation(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<ryo_language::Position>,
        carrier: &mut TextBuffer,
    ) -> LiteralParseOutcome {
        self.literals.string_tokens(file, node, tokens);
        if tokens.is_empty()
            || tokens.iter().any(|token| {
                let spelling = match ryo_language::TreeText::decoded_of(file.table, *token) {
                    ryo_language::TokenText::Decoded(text) => text,
                    ryo_language::TokenText::AsWritten => self.nodes.written(file, *token),
                };
                self.policy
                    .body(RawFormatToken(<&str>::from(spelling)))
                    .is_none()
            })
        {
            return LiteralParseOutcome::Unavailable;
        }
        if file.completeness.syntax != ryo_language::SyntaxCompleteness::Incomplete
            && let AnyNodeRef::ExprStringLiteral(literal) = node
            && <&str>::from(file.text)
                .get(literal.range().start().to_usize()..literal.range().end().to_usize())
                .is_some()
        {
            return self.port.parse_in_place(literal, file.text);
        }
        carrier.0.clear();
        carrier.0.push_str(CARRIER_OPEN);
        for token in tokens.iter() {
            carrier.0.push_str(<&str>::from(
                match ryo_language::TreeText::decoded_of(file.table, *token) {
                    ryo_language::TokenText::Decoded(text) => text,
                    ryo_language::TokenText::AsWritten => self.nodes.written(file, *token),
                },
            ));
            carrier.0.push('\n');
        }
        carrier.0.push(')');
        self.port.parse(
            CarrierInput(&carrier.0),
            LiteralDialect::PythonStringAnnotation,
        )
    }
}

impl<
    R: SemanticNodes + NodeWords,
    L,
    T: LiteralFacts,
    W: WriteLiteralExpressionParsing,
    P: RawFormat,
> LiteralRows for LiteralExpressionReader<L, W, T, R, P>
where
    L: LiteralExpressionOutboundPort,
{
    /// Writes `literal-expression-parse` rows for `file` into `rows`.
    fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralExpressionParseRow>,
    ) {
        let syntax = file.syntax;
        let memo = &mut file.model.words.get_mut().fixed;
        let carrier = &mut file.buffers.text;
        let tokens = &mut file.buffers.positions;
        tokens.clear();
        let outcomes = self
            .nodes
            .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
            .filter_map(|Numbered { id, node }| {
                if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
                    return None;
                }
                Some(LiteralAnswer {
                    id,
                    outcome: self.parsed_as_annotation(&syntax, node, tokens, carrier),
                })
            });
        self.writer.parse_rows(&syntax, outcomes, words, memo, rows);
    }
}
