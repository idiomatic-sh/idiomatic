//! Bind the resolutions projection.
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;

use super::interface::SpecsServicePort;
/// Bind syntax lookup and worker measurement together.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    reader: impl SpecLookupServicePort + Send + Sync + 'static,
    names: impl GoNamesServicePort + Send + Sync + 'static,
) -> impl SpecsServicePort + Send + Sync + 'static {
    super::service::SpecsService::new(instruments, reader, names)
}
