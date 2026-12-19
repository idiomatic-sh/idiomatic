//! Translate percent grammar results into the format reader’s outcomes.
use crate::domain::format_syntax::types::{FormatDialect, FormatInput, FormatParseResult};
use crate::domain::percent_grammar::interface::PercentGrammarServicePort;
use crate::domain::percent_grammar::types::Failure;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use ryo_language::Instruments;
use ryo_language::PointName;

/// The parser used by the Python language composition.
#[derive(Debug)]
pub(super) struct FormatSyntaxRuffLiteralCformatAdapter<I, G> {
    /// Kit selected by the provider composition root.
    instruments: I,
    /// Grammar chosen when linking the worker.
    grammar: G,
}

impl<I, G> FormatSyntaxRuffLiteralCformatAdapter<I, G> {
    /// Bind the inputs for the lifetime of this worker.
    pub(super) const fn new(grammar: G, instruments: I) -> Self {
        Self {
            instruments,
            grammar,
        }
    }
}

impl<I: Instruments, G: PercentGrammarServicePort + Send + Sync + 'static> FormatSyntaxOutboundPort
    for FormatSyntaxRuffLiteralCformatAdapter<I, G>
{
    fn parse(&self, input: FormatInput<'_>, dialect: FormatDialect) -> FormatParseResult {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FormatSyntaxRuffLiteralCformatAdapter.parse)
            )),
            || match dialect {
                FormatDialect::PercentString => match self.grammar.parse_percent_string(input) {
                    Ok(parsed) => FormatParseResult::Parsed(parsed),
                    Err(Failure::Malformed(error)) => FormatParseResult::Malformed(error),
                    Err(Failure::Unavailable) => FormatParseResult::Unavailable,
                },
            },
        )
    }
}
