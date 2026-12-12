//! Primitive call-argument consumers operating on [`GivenArgs`].

use crate::expansion::concepts::state::service::arg_key_ref;
use crate::expansion::concepts::state::types::{
    ArgKeyRef, ColumnText, GivenArgPresence, GivenArgs, LoweredArgValue,
};
use crate::lower::types::{PlanLoweringError, WrittenText};
use instrumentation::Instruments;
use ryo_operators::{
    LiteralText, OptionalColumn, PlanConstant, PlanNumber, StepNumber, WholeNumber,
};
use ryo_ryoql::Argument;
use ryo_ryoql::syntax::service::argument_name_text;
use ryo_table::ColumnName;

/// Build a [`PlanLoweringError::OperatorArgument`] for `given.operator` and `name`.
pub(crate) fn arg_err(given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> PlanLoweringError {
    PlanLoweringError::OperatorArgument {
        operator: WrittenText::from(given.operator.0.to_owned()),
        argument: WrittenText::from(name.0.to_owned()),
    }
}

/// Report whether `given` contains an unconsumed argument named `name`.
pub(crate) fn has_arg(given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> GivenArgPresence {
    if given.arguments.iter().any(|arg| arg.name.0 == name.0) {
        GivenArgPresence::Present
    } else {
        GivenArgPresence::Absent
    }
}

/// Remove and return the value of argument `name` if present.
fn take_raw(given: &mut GivenArgs<'_>, name: ArgKeyRef<'_>) -> Option<LoweredArgValue> {
    let idx = given
        .arguments
        .iter()
        .position(|arg| arg.name.0 == name.0)?;
    Some(given.arguments.remove(idx).value)
}

/// Take a required relation step argument.
pub(crate) fn take_step(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<StepNumber, PlanLoweringError> {
    match take_raw(given, name) {
        Some(LoweredArgValue::Step(step)) => Ok(step),
        Some(LoweredArgValue::Constant(_)) | None => Err(arg_err(given, name)),
    }
}

/// Take a required constant argument.
pub(crate) fn take_constant(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<PlanConstant, PlanLoweringError> {
    match take_raw(given, name) {
        Some(LoweredArgValue::Constant(constant)) => Ok(constant),
        Some(LoweredArgValue::Step(_)) | None => Err(arg_err(given, name)),
    }
}

/// Extract a text string from a constant.
pub(crate) fn as_text(constant: PlanConstant) -> Option<LiteralText> {
    match constant {
        PlanConstant::Text(text) => Some(text),
        PlanConstant::Number(_)
        | PlanConstant::List(_)
        | PlanConstant::Map(_)
        | PlanConstant::Absent => None,
    }
}

/// Extract a borrowed list of column text strings from a constant.
pub(crate) fn constant_string_list(constant: &PlanConstant) -> Option<Vec<ColumnText<'_>>> {
    let PlanConstant::List(items) = constant else {
        return None;
    };
    items
        .iter()
        .map(|item| match item {
            PlanConstant::Text(text) => Some(ColumnText(text.as_ref())),
            PlanConstant::Number(_)
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent => None,
        })
        .collect()
}

/// Take a required text argument.
pub(crate) fn take_text(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<LiteralText, PlanLoweringError> {
    let constant = take_constant(given, name)?;
    as_text(constant).ok_or_else(|| arg_err(given, name))
}

/// Take an optional text argument.
pub(crate) fn take_optional_text(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<Option<LiteralText>, PlanLoweringError> {
    match has_arg(given, name) {
        GivenArgPresence::Present => Ok(Some(take_text(given, name)?)),
        GivenArgPresence::Absent => Ok(None),
    }
}

/// Take a required column name argument.
pub(crate) fn take_column(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<ColumnName, PlanLoweringError> {
    let text = take_text(given, name)?;
    Ok(ColumnName::from(String::from(text)))
}

/// Take an optional column name argument.
pub(crate) fn take_optional_column(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<OptionalColumn, PlanLoweringError> {
    match has_arg(given, name) {
        GivenArgPresence::Present => Ok(OptionalColumn::Written(take_column(given, name)?)),
        GivenArgPresence::Absent => Ok(OptionalColumn::Unwritten),
    }
}

/// Take a required list of texts.
pub(crate) fn take_texts(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<Vec<LiteralText>, PlanLoweringError> {
    let PlanConstant::List(items) = take_constant(given, name)? else {
        return Err(arg_err(given, name));
    };
    items
        .into_iter()
        .map(|item| as_text(item).ok_or_else(|| arg_err(given, name)))
        .collect()
}

/// Take a required list of column names.
pub(crate) fn take_columns(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<Vec<ColumnName>, PlanLoweringError> {
    Ok(take_texts(given, name)?
        .into_iter()
        .map(|text| ColumnName::from(String::from(text)))
        .collect())
}

/// Take a required whole number argument.
pub(crate) fn take_whole(
    given: &mut GivenArgs<'_>,
    name: ArgKeyRef<'_>,
) -> Result<WholeNumber, PlanLoweringError> {
    match take_constant(given, name)? {
        PlanConstant::Number(PlanNumber::Whole(num)) => Ok(num),
        PlanConstant::Number(PlanNumber::Fraction(_))
        | PlanConstant::Text(_)
        | PlanConstant::List(_)
        | PlanConstant::Map(_)
        | PlanConstant::Absent => Err(arg_err(given, name)),
    }
}

/// Resolve repeated names before lowering any call arguments.
#[derive(Debug)]
pub(crate) struct CallArguments<I> {
    /// Shared with the expansion service.
    instruments: I,
}
impl<I: Instruments> CallArguments<I> {
    /// Bind argument resolution to the expansion service's instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Deduplicate call arguments keeping each name at its first position with its last value.
    pub(crate) fn deduplicate_args<'a>(&self, arguments: &'a [Argument]) -> Vec<&'a Argument> {
        let point = concat!(module_path!(), stringify!(::deduplicate_args)).into();
        self.instruments.measure(point, || {
            let mut kept: Vec<&Argument> = Vec::with_capacity(arguments.len());
            for arg in arguments {
                let arg_name = arg_key_ref(argument_name_text(&arg.name));
                if let Some(existing) = kept
                    .iter_mut()
                    .find(|earlier| arg_key_ref(argument_name_text(&earlier.name)) == arg_name)
                {
                    *existing = arg;
                } else {
                    kept.push(arg);
                }
            }
            kept
        })
    }
}
