//! Static binding from the Python composition to its percent-format grammar adapter.
use crate::domain::format_syntax::interface::{
    FormatSyntaxProjectionServicePort as _, FormatSyntaxServicePort,
};
use crate::domain::format_syntax::types::{FormatDialect, FormatInput, PercentOutcome};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::inbound::use_cases::walk::readers::ProjectionReader;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use ryo_language::Dictionary;
use ryo_language::FormatFieldRow;
use ryo_language::FormatParseRow;
use ryo_language::RowsServicePort as Rows;

impl<
    'p,
    P,
    W: FormatSyntaxServicePort<Nodes = G>,
    G: NodeServicePort,
    Lit: LiteralFactsServicePort,
    Out,
> ProjectionReader<'_, (&'p P, &'p W, &'p G, &'p Lit), Out>
where
    P: FormatSyntaxOutboundPort,
{
    /// Streams parsed percent-format outcomes across string nodes without borrowing `self.rows`.
    fn percent_outcomes<'s>(
        &self,
        syntax: SyntaxFile<'s>,
        joined: &'s mut TextBuffer,
    ) -> impl Iterator<Item = PercentOutcome> + use<'p, 's, P, W, G, Lit, Out> {
        let (port, _, nodes, literals) = self.ports;
        let mut candidates = [Node::Constant, Node::JoinedStr]
            .into_iter()
            .flat_map(move |kind| nodes.semantic_nodes_of_kind(&syntax, Kind::Node(kind)));
        std::iter::from_fn(move || {
            for Numbered { id, node } in candidates.by_ref() {
                let crate::domain::literal_facts::types::StringValueMatch::Value(value) =
                    literals.string_value(node, joined)
                else {
                    continue;
                };
                let parsed = match value {
                    StringValue::Known(text) => Some(port.parse(
                        FormatInput(<&str>::from(text)),
                        FormatDialect::PercentString,
                    )),
                    StringValue::Interpolated => None,
                };
                return Some(PercentOutcome { id, parsed });
            }
            None
        })
    }

    /// Writes `format-parse` rows for `file` into `rows`.
    pub(crate) fn fill_format_parse(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<FormatParseRow>,
    {
        let (_, writer, _, _) = self.ports;
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.percent_outcomes(syntax, &mut file.buffers.text);
        W::Projection::from((writer, &mut *self.rows)).parse_rows(&syntax, outcomes, words, memo);
    }

    /// Writes `format-field` rows for `file` into `rows`.
    pub(crate) fn fill_format_field(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<FormatFieldRow>,
    {
        let (_, writer, _, _) = self.ports;
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.percent_outcomes(syntax, &mut file.buffers.text);
        W::Projection::from((writer, &mut *self.rows)).field_rows(&syntax, outcomes, words, memo);
    }
}
