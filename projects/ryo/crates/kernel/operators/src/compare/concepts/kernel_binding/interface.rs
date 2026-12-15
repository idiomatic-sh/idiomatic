//! Access to the predicate binder chosen for a kernel worker.
use crate::compare::interface::CompareServicePort;

/// Share the installed comparator across literal and alternative requests.
pub(crate) trait KernelBindingServicePort {
    /// A single binder with the worker's selection and recorder.
    type Comparison: CompareServicePort;
    /// Borrow the installed binder without copying its selection.
    fn comparison(&self) -> &Self::Comparison;
}
