//! The shape of the data this command does not control: its arguments become the service's request,
//! and the service's report becomes the answer printed.
use crate::outcome::remedy::{Next, PASS_TEXT_REMEDY, RemedyText};
use crate::output::render::types::{AnswerForm, EncodedAnswer};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::io::{Error as IoError, ErrorKind, Result as IoResult};

/// Why the arguments were refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ValidateSchemaError {
    /// The query text is empty.
    #[error("the query text is empty")]
    BlankText,
}

/// The arguments as the command line gives them, offered to the conversion.
struct ValidateArgumentsSchema {
    /// The RyoQL text to check.
    text: String,
}

impl TryFrom<ValidateArgumentsSchema> for ValidateRequest {
    type Error = ValidateSchemaError;

    fn try_from(schema: ValidateArgumentsSchema) -> Result<Self, Self::Error> {
        let query = RyoQlQuery::try_from(QueryView::from(schema.text.as_str()))
            .map_err(|_refused| ValidateSchemaError::BlankText)?;
        Ok(Self {
            text: query,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
    }
}

/// What the command prints: plain text lines, or the same as JSON.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
struct AnswerSchema {
    /// The relations the query reads.
    relations: Vec<String>,
    /// The operations the query uses.
    operators: Vec<String>,
}

impl Display for AnswerSchema {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        writeln!(f, "ok")?;
        writeln!(f, "relations: {}", self.relations.join(", "))?;
        writeln!(f, "operators: {}", self.operators.join(", "))
    }
}

/// The service's request for the arguments.
///
/// # Errors
///
/// Returns [`ValidateSchemaError::BlankText`] for an empty or whitespace-only query text.
pub(super) fn request(text: String) -> Result<ValidateRequest, ValidateSchemaError> {
    ValidateArgumentsSchema { text }.try_into()
}

/// Encodes the command's answer for `report` and `operators` in the representation requested by `form`.
///
/// # Errors
///
/// Returns [`std::io::ErrorKind::InvalidData`] if JSON serialization fails.
pub(super) fn answer(
    report: ValidateReport,
    operators: Vec<String>,
    form: AnswerForm,
) -> IoResult<EncodedAnswer> {
    let schema = AnswerSchema {
        relations: report
            .relations
            .into_iter()
            .map(|name| name.as_ref().to_owned())
            .collect(),
        operators,
    };
    match form {
        AnswerForm::Text => Ok(EncodedAnswer::Text(schema.to_string())),
        AnswerForm::Json => serde_json::to_string(&schema)
            .map(EncodedAnswer::Json)
            .map_err(|error| IoError::new(ErrorKind::InvalidData, error)),
        AnswerForm::None => Ok(EncodedAnswer::None),
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

impl ValidateSchemaError {
    /// What the user does next about a refusal of the arguments.
    #[must_use = "report the remedy alongside the error"]
    pub(crate) fn next_action(&self) -> Next {
        match self {
            Self::BlankText => Next::Fix(RemedyText::from(PASS_TEXT_REMEDY)),
        }
    }
}
