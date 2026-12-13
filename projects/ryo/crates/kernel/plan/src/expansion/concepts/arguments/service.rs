//! Resolve repeated arguments and consume typed values by name.

use crate::expansion::concepts::arguments::interface::{DeduplicateArguments, ReadArguments};
use crate::expansion::concepts::state::service::arg_key_ref;
use crate::expansion::concepts::state::types::LoweredArgValue;
use crate::expansion::concepts::state::types::{ArgKeyRef, GivenArgPresence, GivenArgs};
use crate::lower::types::PlanLoweringError;
use crate::lower::types::WrittenText;
use instrumentation::Instruments;
use ryo_operators::PlanNumber;
use ryo_operators::{LiteralText, OptionalColumn, PlanConstant, StepNumber, WholeNumber};
use ryo_ryoql::Argument;
use ryo_ryoql::syntax::service::argument_name_text;
use ryo_table::ColumnName;

/// Resolve repeated arguments and consume typed values by name.
#[derive(Clone, Debug)]
pub struct ArgumentsService<I> {
    /// The recorder selected by the composition root.
    instruments: I,
}

impl<I: Instruments> ArgumentsService<I> {
    /// Bind the selected collaborators and recorder for expansion.
    #[must_use]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> DeduplicateArguments for ArgumentsService<I> {
    fn deduplicate_args<'a>(&self, arguments: &'a [Argument]) -> Vec<&'a Argument> {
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

impl<I: Instruments> ReadArguments for ArgumentsService<I> {
    fn arg_err(&self, given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> PlanLoweringError {
        PlanLoweringError::OperatorArgument {
            operator: WrittenText::from(given.operator.0.to_owned()),
            argument: WrittenText::from(name.0.to_owned()),
        }
    }
    fn has_arg(&self, given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> GivenArgPresence {
        if given.arguments.iter().any(|arg| arg.name.0 == name.0) {
            GivenArgPresence::Present
        } else {
            GivenArgPresence::Absent
        }
    }
    fn take_step(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<StepNumber, PlanLoweringError> {
        match take_raw(given, name) {
            Some(LoweredArgValue::Step(step)) => Ok(step),
            Some(LoweredArgValue::Constant(_)) | None => Err(self.arg_err(given, name)),
        }
    }
    fn take_constant(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<PlanConstant, PlanLoweringError> {
        match take_raw(given, name) {
            Some(LoweredArgValue::Constant(constant)) => Ok(constant),
            Some(LoweredArgValue::Step(_)) | None => Err(self.arg_err(given, name)),
        }
    }
    fn as_text(&self, constant: PlanConstant) -> Option<LiteralText> {
        match constant {
            PlanConstant::Text(text) => Some(text),
            PlanConstant::Number(_)
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent => None,
        }
    }
    fn take_text(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<LiteralText, PlanLoweringError> {
        let constant = self.take_constant(given, name)?;
        self.as_text(constant)
            .ok_or_else(|| self.arg_err(given, name))
    }
    fn take_optional_text(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<Option<LiteralText>, PlanLoweringError> {
        match self.has_arg(given, name) {
            GivenArgPresence::Present => Ok(Some(self.take_text(given, name)?)),
            GivenArgPresence::Absent => Ok(None),
        }
    }
    fn take_column(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<ColumnName, PlanLoweringError> {
        let text = self.take_text(given, name)?;
        Ok(ColumnName::from(String::from(text)))
    }
    fn take_optional_column(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<OptionalColumn, PlanLoweringError> {
        match self.has_arg(given, name) {
            GivenArgPresence::Present => {
                Ok(OptionalColumn::Written(self.take_column(given, name)?))
            }
            GivenArgPresence::Absent => Ok(OptionalColumn::Unwritten),
        }
    }
    fn take_texts(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<Vec<LiteralText>, PlanLoweringError> {
        let PlanConstant::List(items) = self.take_constant(given, name)? else {
            return Err(self.arg_err(given, name));
        };
        items
            .into_iter()
            .map(|item| self.as_text(item).ok_or_else(|| self.arg_err(given, name)))
            .collect()
    }
    fn take_columns(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<Vec<ColumnName>, PlanLoweringError> {
        Ok(self
            .take_texts(given, name)?
            .into_iter()
            .map(|text| ColumnName::from(String::from(text)))
            .collect())
    }
    fn take_whole(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<WholeNumber, PlanLoweringError> {
        match self.take_constant(given, name)? {
            PlanConstant::Number(PlanNumber::Whole(num)) => Ok(num),
            PlanConstant::Number(PlanNumber::Fraction(_))
            | PlanConstant::Text(_)
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent => Err(self.arg_err(given, name)),
        }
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
