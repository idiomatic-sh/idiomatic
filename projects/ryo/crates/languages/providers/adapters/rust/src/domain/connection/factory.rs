//! Component factory constructing the measured UTF-8 source validation service.

use super::interface::ConnectionServicePort;
use super::service::ConnectionService;
use ryo_language::Instruments;

/// Construct a measured `ConnectionServicePort` bound to `instruments`.
pub(crate) fn new<I>(instruments: I) -> impl ConnectionServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    ConnectionService::new(instruments)
}
