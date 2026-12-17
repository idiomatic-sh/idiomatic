//! Bind the key policy and recorder once per worker.
use super::interface::KeySessionsServicePort;
use super::service::KeyClassesService;
use crate::author::concepts::keys::interface::KeysServicePort;
use instrumentation::Instruments;

/// Select the policies used by each classification session.
pub fn new(
    instruments: impl Instruments,
    keys: impl KeysServicePort + Clone,
) -> impl KeySessionsServicePort + Clone {
    KeyClassesService::new(instruments, keys)
}
