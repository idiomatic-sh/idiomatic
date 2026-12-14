//! Construct the worker's format syntax projection.

use super::interface::FormatSyntaxServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl FormatSyntaxServicePort + Send + Sync + 'static {
    super::service::PercentWriter { instruments, nodes }
}
