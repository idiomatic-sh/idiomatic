//! Bind the worker's literal token reader.
use super::interface::StringTokenServicePort;
/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl StringTokenServicePort + Clone + Send + Sync + 'static {
    super::service::StringTokenService::new(instruments)
}
