//! Operations for roots during witness preparation.
use crate::screen::concepts::compile::types::RootCertificate;
/// Caller-selected certificate policy for one screening scope.
pub(crate) trait RootsServicePort: Send + Sync {
    /// Sort and deduplicate exact certificates, counting only the roots retained.
    fn finalize(&self, certificates: &mut Vec<RootCertificate>);
}
