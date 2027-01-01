//! Factory constructing the profiled `ExprServicePort` implementation.

use super::interface::ExprServicePort;
use super::service::ExprService;
use instrumentation::Instruments;

/// Construct the profiled expression lowering service.
#[must_use = "call ExprServicePort::into_condition on the returned service"]
pub const fn new<I>(instruments: I) -> impl ExprServicePort
where
    I: Instruments,
{
    ExprService::new(instruments)
}
