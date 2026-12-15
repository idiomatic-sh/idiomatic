//! Construct the component behind its contract.
use super::interface::PassesServicePort;
use super::service::PassesService;
use crate::passes::concepts::axis_marks::interface::AxisMarksServicePort;
use crate::passes::concepts::expressions::interface::ExpressionsServicePort;
use crate::passes::concepts::select_marks::interface::SelectMarksServicePort;
use instrumentation::Instruments;

/// Bind the caller's recorder and immediate dependencies.
pub(crate) fn new(
    instruments: impl Instruments,
    expressions: impl ExpressionsServicePort,
    axes: impl AxisMarksServicePort,
    selects: impl SelectMarksServicePort,
) -> impl PassesServicePort {
    PassesService::new(instruments, expressions, axes, selects)
}
