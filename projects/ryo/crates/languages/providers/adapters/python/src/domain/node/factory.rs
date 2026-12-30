//! Construct the syntax coordinate mapper for the Python provider.

use super::interface::NodeServicePort;
use super::service::NodeService;
use ryo_language::Instruments;

/// Construct a `NodeServicePort` bound to `instruments`.
pub(crate) fn new<I>(instruments: I) -> impl NodeServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    NodeService::new(instruments)
}
