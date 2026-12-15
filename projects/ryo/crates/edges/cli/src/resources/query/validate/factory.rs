//! Bind the validation workflow, operator names, recorder and presentation adapter.

use super::command::ValidateCommandService;
use super::interface::ValidateCommandServicePort;
use crate::output::render::interface::Render;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalog;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// Construct the command with the supplied collaborators.
#[must_use = "run the selected command"]
pub(crate) fn new(
    operation: impl ValidateUseCase,
    operators: impl OperatorCatalog,
    kit: impl Instruments,
    output: impl Render,
) -> impl ValidateCommandServicePort {
    ValidateCommandService::new(operation, operators, kit, output)
}
