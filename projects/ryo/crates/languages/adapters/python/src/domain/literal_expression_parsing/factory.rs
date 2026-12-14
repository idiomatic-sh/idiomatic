//! Construct the worker's literal expression parsing projection.

use super::interface::LiteralExpressionParsingServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl LiteralExpressionParsingServicePort + Send + Sync + 'static {
    super::service::LiteralParseWriter { instruments, nodes }
}
