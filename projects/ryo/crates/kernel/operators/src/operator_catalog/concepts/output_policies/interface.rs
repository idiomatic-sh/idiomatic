//! Contract for selecting the worker's built-in set output policies.
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;

/// Retain one recorder across base, literal rows, and union output writers.
pub trait OutputPoliciesServicePort: OutputBindingServicePort + ObservationServicePort {
    /// Borrow the recorder retained across all three set output writers.
    fn observer(&self) -> &Self::Kit;
}
