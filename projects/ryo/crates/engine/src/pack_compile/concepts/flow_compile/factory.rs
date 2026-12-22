//! Bind the provider's contextual vocabulary.
use super::interface::FlowCompileServicePort;
use super::service::FlowCompileService;
use instrumentation::Instruments;
use ryo_language::SyntaxProperty;

/// Create a compiler for the selected grammar.
pub fn new(
    contextual: &'static [SyntaxProperty],
    instruments: impl Instruments,
) -> impl FlowCompileServicePort {
    FlowCompileService::new(contextual, instruments)
}
