//! Bind the resolutions projection.

use super::interface::SpecsServicePort;
use super::service::SpecsService;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use ryo_language::Instruments;
/// Bind syntax lookup and worker measurement together.
pub(crate) fn new(
    instruments: impl Instruments,
    reader: impl SpecLookupServicePort + Send + Sync + 'static,
    names: impl GoNamesServicePort + Send + Sync + 'static,
) -> impl SpecsServicePort + Send + Sync + 'static {
    SpecsService::new(instruments, reader, names)
}
