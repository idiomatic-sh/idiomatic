//! Bind the signature rows projection.

use super::interface::SignaturesServicePort;
use super::service::SignaturesService;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use ryo_language::Instruments;
/// Bind syntax lookup and worker measurement together.
pub(crate) fn new(
    instruments: impl Instruments,
    reader: impl SignatureLookupServicePort + Clone + Send + Sync + 'static,
    names: impl GoNamesServicePort + Clone + Send + Sync + 'static,
) -> impl SignaturesServicePort + Clone + Send + Sync + 'static {
    SignaturesService::new(instruments, reader, names)
}
