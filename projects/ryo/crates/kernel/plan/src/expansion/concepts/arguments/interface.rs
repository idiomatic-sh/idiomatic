//! Resolve repeated arguments and consume typed values by name.

use crate::expansion::concepts::state::types::{ArgKeyRef, GivenArgPresence, GivenArgs};
use crate::lower::types::PlanLoweringError;
use ryo_operators::{LiteralText, OptionalColumn, PlanConstant, StepNumber, WholeNumber};
use ryo_ryoql::Argument;
use ryo_table::ColumnName;

/// Resolve repeated names before lowering relation or constant arguments.
pub trait DeduplicateArguments: Send + Sync {
    /// Deduplicate call arguments keeping each name at its first position with its last value.
    fn deduplicate_args<'a>(&self, arguments: &'a [Argument]) -> Vec<&'a Argument>;
}

/// Read primitive arguments from the remaining named values.
pub trait ReadArguments: Send + Sync {
    /// Build a [`PlanLoweringError::OperatorArgument`] for `given.operator` and `name`.
    fn arg_err(&self, given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> PlanLoweringError;
    /// Report whether `given` contains an unconsumed argument named `name`.
    fn has_arg(&self, given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> GivenArgPresence;
    /// Take a required relation step argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_step(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<StepNumber, PlanLoweringError>;
    /// Take a required constant argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_constant(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<PlanConstant, PlanLoweringError>;
    /// Extract a text string from a constant.
    fn as_text(&self, constant: PlanConstant) -> Option<LiteralText>;
    /// Take a required text argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_text(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<LiteralText, PlanLoweringError>;
    /// Take an optional text argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_optional_text(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<Option<LiteralText>, PlanLoweringError>;
    /// Take a required column name argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_column(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<ColumnName, PlanLoweringError>;
    /// Take an optional column name argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_optional_column(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<OptionalColumn, PlanLoweringError>;
    /// Take a required list of texts.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_texts(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<Vec<LiteralText>, PlanLoweringError>;
    /// Take a required list of column names.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_columns(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<Vec<ColumnName>, PlanLoweringError>;
    /// Take a required whole number argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_whole(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<WholeNumber, PlanLoweringError>;
}
