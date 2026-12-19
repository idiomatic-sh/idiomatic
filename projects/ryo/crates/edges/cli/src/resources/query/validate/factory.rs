//! Bind the validation workflow, operator names, recorder and presentation adapter.

use super::command::ValidateCommandService;
use super::interface::ValidateCommandServicePort;
use crate::output::render::interface::RenderOutboundPort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// Construct the command with the supplied collaborators.
#[must_use = "run the selected command"]
pub(crate) fn new(
    operation: impl ValidateUseCase,
    operators: impl OperatorCatalogServicePort,
    kit: impl Instruments,
    output: impl RenderOutboundPort,
) -> impl ValidateCommandServicePort {
    ValidateCommandService::new(operation, operators, kit, output)
}
