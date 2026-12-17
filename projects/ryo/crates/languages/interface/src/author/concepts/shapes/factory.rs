//! Bind key interning to shape operations.
use super::interface::ShapesServicePort;
use super::service::ShapesService;
use crate::author::concepts::keys::interface::KeysServicePort;
use instrumentation::Instruments;
/// Retain both key policy and recorder for the worker.
pub fn new(
    instruments: impl Instruments,
    keys: impl KeysServicePort + Clone + Send + Sync + 'static,
) -> impl ShapesServicePort + Clone + Send + Sync + 'static {
    ShapesService::new(instruments, keys)
}
