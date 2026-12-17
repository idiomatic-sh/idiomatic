//! Select the worker policy for a projection scan.
use super::service::SelectionPathsService;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use instrumentation::Instruments;

/// Supply the recorder before any file or table is borrowed.
pub fn new<I: Instruments>(kit: I) -> impl SelectionPathsBindingServicePort<Kit = I> {
    SelectionPathsService::new(kit)
}
