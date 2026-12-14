//! Construct the worker's raw format projection.

use super::interface::RawFormatServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl RawFormatServicePort + Send + Sync + 'static {
    super::service::RawFieldWriter { instruments, nodes }
}
