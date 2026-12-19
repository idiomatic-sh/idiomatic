//! Translate brace grammar results into the format reader’s outcomes.
use crate::domain::brace_grammar::interface::BraceGrammarServicePort;
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::BraceFormatResult;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use ryo_language::Instruments;
use ryo_language::PointName;

/// The parser selected for decoded Python brace-format strings.
#[derive(Debug)]
pub(super) struct BraceFormatRuffLiteralBraceformatAdapter<I, G> {
    /// Kit selected by the provider composition root.
    instruments: I,
    /// Grammar chosen when linking the worker.
    grammar: G,
}

impl<I, G> BraceFormatRuffLiteralBraceformatAdapter<I, G> {
    /// Bind the inputs for the lifetime of this worker.
    pub(super) const fn new(grammar: G, instruments: I) -> Self {
        Self {
            instruments,
            grammar,
        }
    }
}

impl<I: Instruments, G: BraceGrammarServicePort + Send + Sync + 'static> BraceFormatOutboundPort
    for BraceFormatRuffLiteralBraceformatAdapter<I, G>
{
    fn parse(&self, input: FormatInput<'_>) -> BraceFormatResult {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BraceFormatRuffLiteralBraceformatAdapter.parse)
            )),
            || match self.grammar.parse_braces(input) {
                Ok(parsed) => BraceFormatResult::Parsed(parsed),
                Err(error) => BraceFormatResult::Malformed(error),
            },
        )
    }
}
