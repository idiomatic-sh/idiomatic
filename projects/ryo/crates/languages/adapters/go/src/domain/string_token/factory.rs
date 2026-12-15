//! Bind the worker's literal token reader.
use super::interface::StringTokenServicePort;
use super::service::StringTokenService;
use ryo_language::Instruments;

/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl StringTokenServicePort + Clone + Send + Sync + 'static {
    StringTokenService::new(instruments)
}
