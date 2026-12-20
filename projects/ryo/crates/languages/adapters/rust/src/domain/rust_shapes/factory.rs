//! Bind key storage and Rust shape semantics once.
use super::interface::RustShapesServicePort;
use super::service::RustShapesService;
use crate::domain::structural_keys::interface::StructuralKeysServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::keys::interface::KeysServicePort;

/// Bind structural rules and the reusable key policy.
pub(crate) fn new(
    instruments: impl Instruments,
    keys: impl KeysServicePort + Send + Sync,
    rules: impl StructuralKeysServicePort + Send + Sync,
) -> impl RustShapesServicePort + Send + Sync {
    RustShapesService::new(instruments, keys, rules)
}
