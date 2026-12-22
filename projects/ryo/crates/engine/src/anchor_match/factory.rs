//! Bind a recorder for all file-local matches.
use super::concepts::guards::interface::GuardsServicePort;
use super::concepts::transitions::interface::TransitionsServicePort;
use super::interface::AnchorMatchServicePort;
use super::service::AnchorMatchService;
use instrumentation::Instruments;
/// Select a visitor factory shared by all sources in a worker.
pub fn new(
    guards: impl GuardsServicePort,
    transitions: impl TransitionsServicePort,
    instruments: impl Instruments,
) -> impl AnchorMatchServicePort {
    AnchorMatchService::new(instruments, guards, transitions)
}
