//! Resolve repeated arguments and consume typed values by name.
use super::constants::POINT_DEDUPLICATE_ARGS;
use crate::arguments::interface::ArgumentsServicePort;
use crate::arguments::types::{
    ArgKeyRef, ColumnNames, GivenArgPresence, GivenArgs, LiteralTexts, LoweredArgValue,
};
use crate::deduplication::interface::DeduplicationServicePort;
use crate::deduplication::types::DeduplicatedArgs;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use instrumentation::Instruments;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::CaptureSeparator;
use ryo_operators::operands::types::OptionalColumn;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::query_syntax::types::Argument;
use ryo_table::table::types::ColumnName;

/// Resolve repeated arguments and consume typed values by name.
#[derive(Clone, Debug)]
pub(super) struct ArgumentsService<I> {
    /// The recorder selected by the composition root.
    instruments: I,
}

impl<I: Instruments> ArgumentsService<I> {
    /// Bind argument resolution to the selected recorder.
    #[must_use = "The selected recorder is only used when the service runs."]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> DeduplicationServicePort for ArgumentsService<I> {
    fn deduplicate_args<'a>(&self, arguments: &'a [Argument]) -> DeduplicatedArgs<'a> {
        // Retain the clock recorded with existing captures across the source move.
        let point = POINT_DEDUPLICATE_ARGS.into();
        self.instruments.measure(point, || {
            let mut kept: Vec<&Argument> = Vec::with_capacity(arguments.len());
            for arg in arguments {
                let arg_name = ArgKeyRef(arg.name.as_ref());
                if let Some(existing) = kept
                    .iter_mut()
                    .find(|earlier| ArgKeyRef(earlier.name.as_ref()) == arg_name)
                {
                    *existing = arg;
                } else {
                    kept.push(arg);
                }
            }
            DeduplicatedArgs(kept)
        })
    }
}

impl<I: Instruments> ArgumentsServicePort for ArgumentsService<I> {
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
    fn require_text(
        &self,
        given: &GivenArgs<'_>,
        name: ArgKeyRef<'_>,
        constant: PlanConstant,
    ) -> Result<LiteralText, PlanLoweringError> {
        match constant {
            PlanConstant::Text(text) => Ok(text),
            PlanConstant::Number(_)
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent => Err(self.arg_err(given, name)),
        }
    }
    fn take_text(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<LiteralText, PlanLoweringError> {
        let constant = self.take_constant(given, name)?;
        self.require_text(given, name, constant)
    }
    fn take_capture_separator(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<CaptureSeparator, PlanLoweringError> {
        match self.has_arg(given, name) {
            GivenArgPresence::Present => {
                Ok(CaptureSeparator::Written(self.take_text(given, name)?))
            }
            GivenArgPresence::Absent => Ok(CaptureSeparator::Unwritten),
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
    ) -> Result<LiteralTexts, PlanLoweringError> {
        let PlanConstant::List(items) = self.take_constant(given, name)? else {
            return Err(self.arg_err(given, name));
        };
        items
            .into_iter()
            .map(|item| self.require_text(given, name, item))
            .collect::<Result<Vec<_>, _>>()
            .map(LiteralTexts)
    }
    fn take_columns(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<ColumnNames, PlanLoweringError> {
        Ok(ColumnNames(
            self.take_texts(given, name)?
                .0
                .into_iter()
                .map(|text| ColumnName::from(String::from(text)))
                .collect(),
        ))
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
