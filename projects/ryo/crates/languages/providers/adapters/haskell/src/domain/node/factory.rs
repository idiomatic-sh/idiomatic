//! Factory for the Haskell field-code encoder.

use super::interface::NodeServicePort;
use super::service::NodeService;
use ryo_language::Instruments;

/// Construct the Haskell field-code encoder service.
pub(crate) fn new<I>(instruments: I) -> impl NodeServicePort + Clone
where
    I: Instruments,
{
    NodeService::new(instruments)
}
