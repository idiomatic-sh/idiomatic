//! Bind the selected scope operations.
/// Classify syntax and encode owner node numbers using the worker's codec.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    cells: impl ryo_language::Cells + Clone + Send + Sync + 'static,
) -> impl super::interface::ScopesServicePort + Clone + Send + Sync + 'static {
    super::service::ScopesService::new(instruments, cells)
}
