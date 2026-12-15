//! Bind the selected resolver and its recorder for one expression traversal.
use super::interface::BindingServicePort;
use super::service::BindingService;
use crate::compare::concepts::scalar_literals::interface::ScalarLiteralsServicePort;
use instrumentation::Instruments;

/// Retain the same worker dictionary and observer across compilation pauses.
pub(crate) fn new<'a>(
    kit: &'a impl Instruments,
    literals: &'a impl ScalarLiteralsServicePort,
) -> impl BindingServicePort + 'a {
    BindingService::new(kit, literals)
}
