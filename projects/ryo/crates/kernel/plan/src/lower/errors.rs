//! Planning and query-judgment errors.

use crate::lower::concepts::refusal::types::{PlanLoweringError, UnknownKind, UnplannedPack};
use crate::lower::constants::{
    ERR_KIND_MID, ERR_KIND_PREFIX, ERR_MISSING_EMIT, ERR_NOT_GIVEN, ERR_OP_ARG_SEP, ERR_OP_PREFIX,
    ERR_RELATION_ARG, ERR_STEP_PREFIX, ERR_STEP_SEP, ERR_UNKNOWN_FRAGMENT, ERR_UNKNOWN_PARAM,
    ERR_UNKNOWN_STEP, ERR_UNNAMED_COL, ERR_UNPLANNED_PREFIX, ERR_UNREAD, LANG_SEP,
    PACK_ALIAS_SPACE, PACK_LINE_SEP, PACK_UNPLANNED_PREFIX,
};
use ryo_operators::{OperatorFault, StepNumber};
use ryo_ryoql::{Attribution, CheckError, QuerySpan, RefusedQuery};
use std::fmt;

/// Why a rule identifier is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, thiserror::Error)]
pub enum RuleIdSchemaError {
    /// The text was empty or contained only whitespace.
    #[error("a rule id is not blank")]
    Blank,
}

/// Why a rule or query cannot be planned.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub enum PlanError {
    /// Schema lookup failed at admission, preserving the operator diagnostic.
    Admission {
        /// Identifies the step whose shape lookup failed.
        step: StepNumber,
        /// Retains the innermost fragment source and enclosing trace.
        origin: Attribution,
        /// Preserves the offending written span through split.
        span: QuerySpan,
        /// Keeps the original operator refusal and shape.
        fault: OperatorFault,
    },
    /// The rule writes no emit.
    MissingEmit,
    /// A kind word no linked language names.
    UnknownKind(UnknownKind),
    /// The lowering refused the rule.
    Unplanned(PlanLoweringError),
    /// A typed check refused it (`judge` only).
    Refused(CheckError),
    /// One or more rules in an observing rule's pack were refused.
    UnplannedPack(UnplannedPack),
}

/// Write one [`PlanLoweringError`] with build 139's exact wording.
fn write_lowering_error(
    error: &PlanLoweringError,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match error {
        PlanLoweringError::Unread(message) => {
            formatter.write_str(ERR_UNREAD)?;
            formatter.write_str(message.as_ref())
        }
        PlanLoweringError::UnknownStep(name) => {
            formatter.write_str(ERR_UNKNOWN_STEP)?;
            formatter.write_str(name.as_ref())
        }
        PlanLoweringError::UnknownParameter(name) => {
            formatter.write_str(ERR_UNKNOWN_PARAM)?;
            formatter.write_str(name.as_ref())
        }
        PlanLoweringError::NotGiven(name) => {
            formatter.write_str(ERR_NOT_GIVEN)?;
            formatter.write_str(name.as_ref())
        }
        PlanLoweringError::UnknownFragment(name) => {
            formatter.write_str(ERR_UNKNOWN_FRAGMENT)?;
            formatter.write_str(name.as_ref())
        }
        PlanLoweringError::RelationArgument(name) => {
            formatter.write_str(ERR_RELATION_ARG)?;
            formatter.write_str(name.as_ref())
        }
        PlanLoweringError::UnnamedColumn => formatter.write_str(ERR_UNNAMED_COL),
        PlanLoweringError::OperatorArgument { operator, argument } => {
            formatter.write_str(ERR_OP_PREFIX)?;
            formatter.write_str(operator.as_ref())?;
            formatter.write_str(ERR_OP_ARG_SEP)?;
            formatter.write_str(argument.as_ref())
        }
    }
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Admission { step, fault, .. } => {
                f.write_str(ERR_STEP_PREFIX)?;
                fmt::Display::fmt(&usize::from(*step), f)?;
                f.write_str(ERR_STEP_SEP)?;
                fmt::Display::fmt(fault, f)
            }
            Self::MissingEmit => f.write_str(ERR_MISSING_EMIT),
            Self::UnknownKind(unknown) => {
                f.write_str(ERR_KIND_PREFIX)?;
                f.write_str(unknown.word.as_ref())?;
                f.write_str(ERR_KIND_MID)?;
                for (index, language) in unknown.languages.iter().enumerate() {
                    if index > 0 {
                        f.write_str(LANG_SEP)?;
                    }
                    f.write_str(language.as_ref())?;
                }
                Ok(())
            }
            Self::Unplanned(reason) => {
                f.write_str(ERR_UNPLANNED_PREFIX)?;
                write_lowering_error(reason, f)
            }
            Self::Refused(error) => fmt::Display::fmt(&RefusedQuery::from(error.clone()), f),
            Self::UnplannedPack(pack) => {
                for (index, line) in pack.lines.iter().enumerate() {
                    if index > 0 {
                        f.write_str(PACK_LINE_SEP)?;
                    }
                    f.write_str(PACK_UNPLANNED_PREFIX)?;
                    f.write_str(line.alias.as_ref())?;
                    f.write_str(PACK_ALIAS_SPACE)?;
                    write_lowering_error(&line.reason, f)?;
                }
                Ok(())
            }
        }
    }
}
