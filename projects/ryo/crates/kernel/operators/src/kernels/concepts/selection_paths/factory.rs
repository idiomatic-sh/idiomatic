//! Retain the worker selected at kernel composition.
use super::service::SelectionPathsService;
use crate::kernels::concepts::selection_worker::interface::{
    SelectionPathBindingServicePort, SelectionWorkerServicePort,
};

/// Use the same observer, evaluator and grouping policy across every projection.
pub(crate) fn new(
    owner: &impl SelectionWorkerServicePort,
) -> impl SelectionPathBindingServicePort + '_ {
    SelectionPathsService::new(owner)
}
