//! Bind the selected scope operations.
use super::interface::ScopesServicePort;
use super::service::ScopesService;
use ryo_language::{Cells, Instruments};
/// Classify syntax and encode owner node numbers using the worker's codec.
pub(crate) fn new(
    instruments: impl Instruments,
    cells: impl Cells + Clone + Send + Sync + 'static,
) -> impl ScopesServicePort + Clone + Send + Sync + 'static {
    ScopesService::new(instruments, cells)
}
