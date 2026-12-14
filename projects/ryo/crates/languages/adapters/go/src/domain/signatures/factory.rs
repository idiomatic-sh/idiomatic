//! Bind the signature rows projection.
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;

use super::interface::SignaturesServicePort;
/// Bind syntax lookup and worker measurement together.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    reader: impl SignatureLookupServicePort + Clone + Send + Sync + 'static,
    names: impl GoNamesServicePort + Clone + Send + Sync + 'static,
) -> impl SignaturesServicePort + Clone + Send + Sync + 'static {
    super::service::SignaturesService::new(instruments, reader, names)
}
