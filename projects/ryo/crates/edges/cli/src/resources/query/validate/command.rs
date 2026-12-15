//! Check the supplied query and present the validator's answer.

use super::interface::{ValidateArguments, ValidateCommandServicePort};
use crate::outcome::Outcome;
use crate::output::{PresentationServicePort as _, render::interface::Render};
use ryo_operators::operator_catalog::interface::OperatorCatalog;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

/// Composed `query validate` command owning its validator use case, operator catalog, and render.
pub(super) struct ValidateCommandService<V, C, I, R> {
    /// Pre-wired standalone validator use case.
    operation: V,
    /// Pre-wired operator catalog for spelling validated operator names.
    operators: C,
    /// Measuring kit supplied by the command composition root.
    kit: I,
    /// Render adapter selected for this invocation.
    render: R,
}

impl<V, C, I, R> ValidateCommandService<V, C, I, R> {
    /// Constructs a composed `query validate` command from its wired collaborators.
    #[must_use = "invoke run() on ValidateCommandService"]
    pub(super) fn new(operation: V, operators: C, kit: I, render: R) -> Self {
        Self {
            operation,
            operators,
            kit,
            render,
        }
    }
}

impl<V, C, I, R: Render> ValidateCommandService<V, C, I, R>
where
    V: ValidateUseCase,
    C: OperatorCatalog,
    I: instrumentation::Instruments,
{
    /// Executes `request` once through the composed validator and spells its report into an answer.
    ///
    /// # Errors
    ///
    /// Returns [`ValidateError`] when the query fails validation.
    fn execute(
        &self,
        request: ValidateRequest,
    ) -> Result<impl crate::output::render::interface::Encoded, ValidateError> {
        let report = self.operation.validate(request)?;
        let operators = report
            .operators
            .iter()
            .copied()
            .map(|name| <&str>::from(self.operators.word(name)).to_owned())
            .collect();
        Ok(super::schemas::answer(report, operators))
    }

    /// Checks `arguments`, executes the composed validator once, and shapes its answer; when it
    /// cannot answer, prints the error and returns the exit outcome.
    fn answer(
        &self,
        arguments: ValidateArguments,
    ) -> Result<impl crate::output::render::interface::Encoded, Outcome> {
        let render = &self.render;
        let request = super::schemas::request(arguments.text)
            .map_err(|error| render.fail(&error, Outcome::Failure))?;
        self.execute(request)
            .map_err(|error| render.fail(&error, Outcome::Error))
    }
}

impl<V, C, I, R> ValidateCommandServicePort for ValidateCommandService<V, C, I, R>
where
    V: ValidateUseCase,
    C: OperatorCatalog,
    I: instrumentation::Instruments,
    R: Render,
{
    fn run(&self, arguments: ValidateArguments) -> Outcome {
        self.kit
            .measure(crate::edge::CommandPoint::Validate.into(), || {
                match self.answer(arguments) {
                    Ok(verdict) => self.render.present(&verdict, Outcome::Success),
                    Err(outcome) => outcome,
                }
            })
    }
}
