//! Resolve repeated arguments and consume typed values by name.

use crate::arguments::types::{ArgKeyRef, ColumnNames, GivenArgPresence, GivenArgs, LiteralTexts};
use crate::lower::errors::PlanLoweringError;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::CaptureSeparator;
use ryo_operators::operands::types::OptionalColumn;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;

/// Read primitive arguments from the remaining named values.
pub trait ArgumentsServicePort: Send + Sync {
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
    ///
    /// # Errors
    ///
    /// Returns the enclosing argument's diagnostic for non-text values.
    fn require_text(
        &self,
        given: &GivenArgs<'_>,
        name: ArgKeyRef<'_>,
        constant: PlanConstant,
    ) -> Result<LiteralText, PlanLoweringError>;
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
    /// Read the optional capture separator.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_capture_separator(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<CaptureSeparator, PlanLoweringError>;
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
    ) -> Result<LiteralTexts, PlanLoweringError>;
    /// Take a required list of column names.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_columns(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<ColumnNames, PlanLoweringError>;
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
