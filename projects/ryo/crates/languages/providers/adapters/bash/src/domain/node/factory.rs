//! Construct the Bash `NodeServicePort`.

use super::interface::NodeServicePort;
use super::service::NodeService;
use ryo_language::Instruments;

/// Construct a Bash field-code encoder bound to `instruments`.
pub(crate) fn new<I>(instruments: I) -> impl NodeServicePort + Clone
where
    I: Instruments,
{
    NodeService::new(instruments)
}
