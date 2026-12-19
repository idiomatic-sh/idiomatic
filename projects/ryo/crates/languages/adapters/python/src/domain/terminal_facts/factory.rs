//! Bind the outcome algebra to syntax and spelling for the worker.
use super::interface::TerminalFactsServicePort;
use super::service::TerminalFactsService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::terminal_flow::interface::TerminalFlowServicePort;
use ryo_language::Instruments;
/// Select one terminal path projection for all files.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    flow: impl TerminalFlowServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl TerminalFactsServicePort + Send + Sync + 'static {
    TerminalFactsService::new(spelling, nodes, flow, instruments)
}
