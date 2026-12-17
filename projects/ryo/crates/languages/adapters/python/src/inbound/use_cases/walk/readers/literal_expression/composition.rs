//! Bind syntactic literal validity independently of embedded AST publication.
use crate::domain::literal_expression_parsing::constants::CARRIER_OPEN;
use crate::domain::literal_expression_parsing::interface::{
    LiteralExpressionParsingProjectionServicePort as _, LiteralExpressionParsingServicePort,
};
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralAnswer, LiteralDialect, LiteralParseOutcome,
};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model::types::TextBuffer;
use crate::inbound::use_cases::walk::readers::ProjectionReader;

use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::types::RawFormatToken;
use crate::domain::syntax::types::Kind;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;
use ryo_language::Dictionary;
use ryo_language::LiteralExpressionParseRow;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TokenText;
use ryo_language::author::types::SyntaxCompleteness;

/// Fills `literal-expression-parse` rows through an injected `LiteralExpressionOutboundPort`.
pub(crate) struct LiteralExpressionReader<'p, L, W, G, T> {
    /// Selected syntax reader.
    pub(crate) nodes: &'p G,
    /// Source string projection.
    pub(crate) literals: &'p T,

    /// Whole-file writer for the streamed parse outcomes.
    writer: &'p W,
    /// Injected string-annotation parser port.
    port: &'p L,
}

impl<
    'p,
    L,
    W: LiteralExpressionParsingServicePort<Nodes = G>,
    G: NodeServicePort,
    T: LiteralFactsServicePort,
> LiteralExpressionReader<'p, L, W, G, T>
where
    L: LiteralExpressionOutboundPort,
{
    /// Bind the injected grammar and worker for one requested relation.
    pub(crate) fn new(port: &'p L, writer: &'p W, nodes: &'p G, literals: &'p T) -> Self {
        Self {
            nodes,
            literals,
            writer,
            port,
        }
    }

    /// Evaluates whether the string literal at `node` parses as a Python type annotation expression.
    fn parsed_as_annotation(
        &self,
        file: &SyntaxFile<'_>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<Position>,
        carrier: &mut TextBuffer,
    ) -> LiteralParseOutcome {
        self.literals.string_tokens(file, node, tokens);
        if tokens.is_empty()
            || tokens.iter().any(|token| {
                let spelling = match self.writer.decoded(file.table, *token) {
                    TokenText::Decoded(text) => text,
                    TokenText::AsWritten => self.nodes.written(file, *token),
                };
                self.literals
                    .raw_body(RawFormatToken(<&str>::from(spelling)))
                    .is_none()
            })
        {
            return LiteralParseOutcome::Unavailable;
        }
        if file.completeness.syntax != SyntaxCompleteness::Incomplete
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
                match self.writer.decoded(file.table, *token) {
                    TokenText::Decoded(text) => text,
                    TokenText::AsWritten => self.nodes.written(file, *token),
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
    L,
    W: LiteralExpressionParsingServicePort<Nodes = G>,
    G: NodeServicePort,
    T: LiteralFactsServicePort,
    Out,
> ProjectionReader<'_, LiteralExpressionReader<'_, L, W, G, T>, Out>
where
    L: LiteralExpressionOutboundPort,
{
    /// Writes `literal-expression-parse` rows for `file` into `rows`.
    pub(crate) fn fill_parse(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<LiteralExpressionParseRow>,
    {
        let rows = &mut *self.rows;
        let syntax = file.syntax;
        let memo = &mut file.model.words.get_mut().fixed;
        let carrier = &mut file.buffers.text;
        let tokens = &mut file.buffers.positions;
        tokens.clear();
        let outcomes = self
            .reader
            .nodes
            .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
            .filter_map(|Numbered { id, node }| {
                if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
                    return None;
                }
                Some(LiteralAnswer {
                    id,
                    outcome: self
                        .reader
                        .parsed_as_annotation(&syntax, node, tokens, carrier),
                })
            });
        W::Projection::from((self.reader.writer, &mut *rows))
            .parse_rows(&syntax, outcomes, words, memo);
    }
}
