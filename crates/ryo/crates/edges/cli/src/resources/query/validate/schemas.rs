//! The shape of the data this command does not control: its arguments become the service's request,
//! and the service's report becomes the answer printed.

use crate::outcome::remedy::{Next, PASS_TEXT_REMEDY, Remedy, RemedyText};
use instrumentation::Instruments;
use ryo_operators::{OperatorCatalog as _, OperatorCatalogService};
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_validate::{ValidateReport, ValidateRequest};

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
pub(super) struct AnswerSchema {
    /// The relations the query reads.
    pub(super) relations: Vec<String>,
    /// The operations the query uses.
    pub(super) operators: Vec<String>,
}

impl std::fmt::Display for AnswerSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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

/// The answer printed for the service's report, spelling each operator through the catalog.
#[must_use = "present AnswerSchema through crate::output::present"]
pub(super) fn answer<I>(report: ValidateReport, kit: I) -> AnswerSchema
where
    I: Instruments,
{
    let catalog = OperatorCatalogService::new(kit);
    AnswerSchema {
        relations: report
            .relations
            .into_iter()
            .map(|name| name.as_ref().to_owned())
            .collect(),
        operators: report
            .operators
            .into_iter()
            .map(|name| <&str>::from(catalog.word(name)).to_owned())
            .collect(),
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// What the user does next about a refusal of the arguments.
impl Remedy for ValidateSchemaError {
    fn next(&self) -> Next {
        match self {
            Self::BlankText => Next::Fix(RemedyText::from(PASS_TEXT_REMEDY)),
        }
    }
}

impl crate::output::render::interface::Encoded for AnswerSchema {
    fn json(&self, to: &mut dyn std::io::Write) -> std::io::Result<()> {
        serde_json::to_writer(to, self).map_err(std::io::Error::from)
    }
}
