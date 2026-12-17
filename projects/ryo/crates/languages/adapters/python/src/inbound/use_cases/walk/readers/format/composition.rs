//! Static binding from the Python composition to its percent-format grammar adapter.
use crate::domain::format_syntax::interface::{
    FormatSyntaxProjectionServicePort as _, FormatSyntaxServicePort,
};
use crate::domain::format_syntax::types::{FormatDialect, FormatInput, PercentOutcome};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;
use crate::inbound::use_cases::walk::readers::ProjectionReader;

use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use ryo_language::Dictionary;
use ryo_language::FormatFieldRow;
use ryo_language::FormatParseRow;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;

/// Fills decoded percent-format rows through an injected grammar and writer.
pub(crate) struct FormatReader<'p, F, W, G, Lit> {
    /// Selected literal decoder.
    pub(crate) literals: &'p Lit,
    /// Selected syntax reader.
    pub(crate) nodes: &'p G,

    /// Grammar selected at provider construction.
    port: &'p F,
    /// Projection bound to the requested worker.
    writer: &'p W,
}

impl<'p, P, W: FormatSyntaxServicePort<Nodes = G>, G: NodeServicePort, Lit: LiteralFactsServicePort>
    FormatReader<'p, P, W, G, Lit>
where
    P: FormatSyntaxOutboundPort,
{
    /// Bind the injected grammar and worker for one requested relation.
    pub(crate) fn new(port: &'p P, writer: &'p W, nodes: &'p G, literals: &'p Lit) -> Self {
        Self {
            literals,
            nodes,
            port,
            writer,
        }
    }

    /// Keep all grammar results, including malformed and unavailable answers.
    fn outcome(&self, id: Position, value: StringValue<'_>) -> PercentOutcome {
        let parsed = match value {
            StringValue::Known(text) => Some(self.port.parse(
                FormatInput(<&str>::from(text)),
                FormatDialect::PercentString,
            )),
            StringValue::Interpolated => None,
        };
        PercentOutcome { id, parsed }
    }

    /// Preserve the ordinary-then-interpolated traversal, releasing each parse before reading another.
    fn parsed_strings(
        &self,
        file: &SyntaxFile<'_>,
        joined: &mut TextBuffer,
    ) -> impl Iterator<Item = PercentOutcome> {
        [Node::Constant, Node::JoinedStr]
            .into_iter()
            .flat_map(move |kind| self.nodes.semantic_nodes_of_kind(file, Kind::Node(kind)))
            .filter_map(move |Numbered { id, node }| {
                let value = self.literals.string_value(node, joined)?;
                Some(self.outcome(id, value))
            })
    }
}
impl<
    P,
    W: FormatSyntaxServicePort<Nodes = G>,
    G: NodeServicePort,
    Lit: LiteralFactsServicePort,
    Out,
> ProjectionReader<'_, FormatReader<'_, P, W, G, Lit>, Out>
where
    P: FormatSyntaxOutboundPort,
{
    /// Writes `format-parse` rows for `file` into `rows`.
    pub(crate) fn fill_parse(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<FormatParseRow>,
    {
        let rows = &mut *self.rows;
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.reader.parsed_strings(&syntax, &mut file.buffers.text);
        W::Projection::from((self.reader.writer, &mut *rows))
            .parse_rows(&syntax, outcomes, words, memo);
    }

    /// Writes `format-field` rows for `file` into `rows`.
    pub(crate) fn fill_field(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<FormatFieldRow>,
    {
        let rows = &mut *self.rows;
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.reader.parsed_strings(&syntax, &mut file.buffers.text);
        W::Projection::from((self.reader.writer, &mut *rows))
            .field_rows(&syntax, outcomes, words, memo);
    }
}
