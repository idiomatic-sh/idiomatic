//! Planning and query-judgment errors.

use crate::lower::constants::ERR_KIND_MID;
use crate::lower::constants::ERR_KIND_PREFIX;
use crate::lower::constants::ERR_MISSING_EMIT;
use crate::lower::constants::ERR_NOT_GIVEN;
use crate::lower::constants::ERR_OP_ARG_SEP;
use crate::lower::constants::ERR_OP_PREFIX;
use crate::lower::constants::ERR_RELATION_ARG;
use crate::lower::constants::ERR_STEP_PREFIX;
use crate::lower::constants::ERR_STEP_SEP;
use crate::lower::constants::ERR_UNKNOWN_FRAGMENT;
use crate::lower::constants::ERR_UNKNOWN_PARAM;
use crate::lower::constants::ERR_UNKNOWN_STEP;
use crate::lower::constants::ERR_UNNAMED_COL;
use crate::lower::constants::ERR_UNPLANNED_PREFIX;
use crate::lower::constants::ERR_UNREAD;
use crate::lower::constants::LANG_SEP;
use crate::lower::constants::PACK_ALIAS_SPACE;
use crate::lower::constants::PACK_LINE_SEP;
use crate::lower::constants::PACK_UNPLANNED_PREFIX;
use crate::lower::constants::{ERR_FIELD_MID, ERR_FIELD_PREFIX};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::RefusedQuery;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::QuerySpan;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

use ryo_relations::description::types::LanguageName;
use ryo_relations::description::types::{FieldWord, KindWord};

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
    /// A child field no linked language names.
    UnknownField(UnknownField),
    /// The lowering refused the rule.
    Unplanned(PlanLoweringError),
    /// A typed check refused it (`judge` only).
    Refused(CheckError),
    /// One or more rules in an observing rule's pack were refused.
    UnplannedPack(UnplannedPack),
}

/// Write one [`PlanLoweringError`] with build 139's exact wording.
fn write_lowering_error(error: &PlanLoweringError, formatter: &mut Formatter<'_>) -> FmtResult {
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

/// Write the checked language names in provider order.
fn write_languages(languages: &[LanguageName], formatter: &mut Formatter<'_>) -> FmtResult {
    for (index, language) in languages.iter().enumerate() {
        if index > 0 {
            formatter.write_str(LANG_SEP)?;
        }
        formatter.write_str(language.as_ref())?;
    }
    Ok(())
}

impl Display for PlanError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Admission { step, fault, .. } => {
                f.write_str(ERR_STEP_PREFIX)?;
                Display::fmt(&usize::from(*step), f)?;
                f.write_str(ERR_STEP_SEP)?;
                Display::fmt(fault, f)
            }
            Self::MissingEmit => f.write_str(ERR_MISSING_EMIT),
            Self::UnknownKind(unknown) => {
                f.write_str(ERR_KIND_PREFIX)?;
                f.write_str(unknown.word.as_ref())?;
                f.write_str(ERR_KIND_MID)?;
                write_languages(&unknown.languages, f)
            }
            Self::UnknownField(unknown) => {
                f.write_str(ERR_FIELD_PREFIX)?;
                f.write_str(unknown.word.as_ref())?;
                f.write_str(ERR_FIELD_MID)?;
                write_languages(&unknown.languages, f)
            }
            Self::Unplanned(reason) => {
                f.write_str(ERR_UNPLANNED_PREFIX)?;
                write_lowering_error(reason, f)
            }
            Self::Refused(error) => Display::fmt(&RefusedQuery::from(error.clone()), f),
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

/// An observing rule's pack refusal containing one line per refused rule in recording order.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct UnplannedPack {
    /// Refusal lines in recording order.
    pub lines: Vec<UnplannedLine>,
}

/// One refusal line inside an [`UnplannedPack`].
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct UnplannedLine {
    /// Pack alias (`query` or `producer {i}`).
    pub alias: PackAlias,
    /// Why lowering refused this rule.
    pub reason: PlanLoweringError,
}

/// A rule's alias within an observing pack refusal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PackAlias(String);

impl From<String> for PackAlias {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<PackAlias> for String {
    fn from(value: PackAlias) -> Self {
        value.0
    }
}

impl AsRef<str> for PackAlias {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A syntax kind word not named by any linked language vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownKind {
    /// The unrecognized kind word.
    pub word: KindWord,
    /// The languages whose vocabularies were checked.
    pub languages: Vec<LanguageName>,
}

/// An edge field absent from every linked provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownField {
    /// The unrecognized field.
    pub word: FieldWord,
    /// Languages checked for that spelling.
    pub languages: Vec<LanguageName>,
}

/// Why lowering refused a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanLoweringError {
    /// A parameter no caller supplied.
    NotGiven(WrittenText),
    /// An operator argument the operator does not accept.
    OperatorArgument {
        /// The operator name.
        operator: WrittenText,
        /// The rejected argument.
        argument: WrittenText,
    },
    /// A relation argument that names neither a relation nor a step.
    RelationArgument(WrittenText),
    /// An imported fragment absent from the catalog.
    UnknownFragment(WrittenText),
    /// A parameter reference not declared by the document.
    UnknownParameter(WrittenText),
    /// A step reference not defined above the line.
    UnknownStep(WrittenText),
    /// A computed column kept in select without an `as` name.
    UnnamedColumn,
    /// A rule whose query text failed to parse.
    Unread(WrittenText),
}

/// Text as written in a query, quoted in a refusal or validated into a [`crate::lower::schema::RuleId`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WrittenText(String);

impl From<String> for WrittenText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<WrittenText> for String {
    fn from(value: WrittenText) -> Self {
        value.0
    }
}

impl AsRef<str> for WrittenText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
