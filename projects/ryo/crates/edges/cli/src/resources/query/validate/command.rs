//! `query validate`: parses, checks, composes, calls the service, presents.

use crate::outcome::Outcome;
use ryo_operators::operator_catalog::interface::OperatorCatalog;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

/// The arguments of `query validate`.
#[derive(Clone, Debug, clap::Args)]
#[command(
    after_help = "Examples:\n  ryo query validate --text 'let f = select * from \"function\"; emit f subject file key(file);'"
)]
pub(crate) struct ValidateArguments {
    /// The RyoQL text to check.
    #[arg(long)]
    pub(super) text: String,
}

/// Composed `query validate` command owning its validator use case, operator catalog, and render.
pub(crate) struct ValidateCommand<'a, V, C, I> {
    /// Pre-wired standalone validator use case.
    validator: V,
    /// Pre-wired operator catalog for spelling validated operator names.
    operators: C,
    /// Measuring kit supplied by the command composition root.
    kit: I,
    /// Render adapter selected for this invocation.
    // ignore: idiomatic.arch/no-dyn-trait - CLI presentation boundary dispatches runtime-selected Render adapter
    render: &'a dyn crate::output::render::interface::Render,
}

impl<'a, V, C, I> ValidateCommand<'a, V, C, I> {
    /// Constructs a composed `query validate` command from its wired collaborators.
    #[must_use = "invoke execute(), answer(), or run() on ValidateCommand"]
    pub(crate) fn new(
        validator: V,
        operators: C,
        kit: I,
        // ignore: idiomatic.arch/no-dyn-trait - CLI presentation boundary dispatches runtime-selected Render adapter
        render: &'a dyn crate::output::render::interface::Render,
    ) -> Self {
        Self {
            validator,
            operators,
            kit,
            render,
        }
    }
}

impl<V, C, I> ValidateCommand<'_, V, C, I>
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
    pub(super) fn execute(
        &self,
        request: ValidateRequest,
    ) -> Result<impl crate::output::render::interface::Encoded, ValidateError> {
        let report = self.validator.validate(request)?;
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
    pub(super) fn answer(
        &self,
        arguments: ValidateArguments,
    ) -> Result<impl crate::output::render::interface::Encoded, Outcome> {
        let render = self.render;
        let request = super::schemas::request(arguments.text)
            .map_err(|error| render.fail(&error, Outcome::Failure))?;
        self.execute(request)
            .map_err(|error| render.fail(&error, Outcome::Error))
    }

    /// Runs `query validate`: checks its arguments through its schemas, calls its composed service
    /// once, and prints the answer in the format `--format` chose.
    pub(crate) fn run(&self, arguments: ValidateArguments) -> Outcome {
        self.kit
            .measure(crate::edge::CommandPoint::Validate.into(), || {
                match self.answer(arguments) {
                    Ok(verdict) => self.render.present(&verdict, Outcome::Success),
                    Err(outcome) => outcome,
                }
            })
    }
}
