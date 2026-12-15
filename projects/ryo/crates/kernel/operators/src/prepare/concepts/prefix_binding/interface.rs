//! Bind prefix compilation stages to the planner.
use crate::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;

/// Assemble the stages selected by the worker with the same recorder and dictionary.
pub(crate) trait PrefixBindingServicePort {
    /// Borrow the planner context for one prefix compilation.
    fn prefix_compiler(&self) -> impl PrefixCompilationServicePort;
}
