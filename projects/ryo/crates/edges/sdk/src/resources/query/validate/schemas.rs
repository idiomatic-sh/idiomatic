//! Checked wire shapes for the `query validate` entry.

use super::errors::ValidateError;
use super::types::{
    CheckedValidateRequest, QueryBundleSchema, QueryCatalogSchema, QueryModuleCatalog,
    QueryModuleSchema, QueryModuleSource, QueryTextSchema, ValidateRequest,
};
use crate::domain::query::types::RyoQlQuery;
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QuerySpan, QueryView, RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::errors::QueryBundleError;
use ryo_ryoql::ryo_ql_syntax::schema::{
    QueryBundle as CoreQueryBundle, QueryModuleCatalog as CoreQueryModuleCatalog,
    QueryModuleSource as CoreQueryModuleSource, RyoQlQuery as CoreRyoQlQuery,
};
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Refusal message emitted when a validation request supplies a blank root query document.
const BLANK_QUERY_MESSAGE: &str = "query text is blank";

impl TryFrom<&str> for RyoQlQuery {
    type Error = QueryBundleError;

    fn try_from(text: &str) -> Result<Self, Self::Error> {
        CoreRyoQlQuery::try_from(QueryView::from(text)).map(Self::from)
    }
}

impl TryFrom<QueryTextSchema> for RyoQlQuery {
    type Error = QueryBundleError;

    fn try_from(schema: QueryTextSchema) -> Result<Self, Self::Error> {
        Self::try_from(schema.0.as_str())
    }
}

impl TryFrom<QueryModuleSchema<'_>> for QueryModuleSource {
    type Error = QueryBundleError;

    fn try_from(schema: QueryModuleSchema<'_>) -> Result<Self, Self::Error> {
        CoreQueryModuleSource::try_from(QueryModuleText {
            id: schema.id,
            text: schema.text,
        })
        .map(Self::from)
    }
}

impl TryFrom<QueryCatalogSchema> for QueryModuleCatalog {
    type Error = QueryBundleError;

    fn try_from(schema: QueryCatalogSchema) -> Result<Self, Self::Error> {
        let sources: Vec<CoreQueryModuleSource> = schema
            .0
            .into_iter()
            .map(CoreQueryModuleSource::from)
            .collect();
        CoreQueryModuleCatalog::try_from(sources).map(Self::from)
    }
}

impl TryFrom<QueryBundleSchema<'_>> for RyoQlQuery {
    type Error = QueryBundleError;

    fn try_from(schema: QueryBundleSchema<'_>) -> Result<Self, Self::Error> {
        CoreRyoQlQuery::try_from(CoreQueryBundle {
            id: schema.id,
            text: schema.text,
            catalog: &schema.catalog.0,
        })
        .map(Self::from)
    }
}

/// Caller-supplied validation request checked to have a non-blank root document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ValidateRequestSchema {
    /// Candidate validation request.
    pub(super) request: ValidateRequest,
}

/// Refusal returned when a validation request's root query text is blank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidateRequestSchemaError {
    /// Root query text contained only whitespace.
    BlankRoot,
}

impl TryFrom<ValidateRequestSchema> for CheckedValidateRequest {
    type Error = ValidateRequestSchemaError;

    fn try_from(schema: ValidateRequestSchema) -> Result<Self, Self::Error> {
        if <&str>::from(schema.request.text.root_text())
            .trim()
            .is_empty()
        {
            return Err(ValidateRequestSchemaError::BlankRoot);
        }
        Ok(Self(schema.request))
    }
}

/// Decodes `request` through [`ValidateRequestSchema`], mapping blank roots into [`ValidateError`].
///
/// # Errors
///
/// Returns [`ValidateError::Refused`] when the root query text is blank.
pub(super) fn read(request: ValidateRequest) -> Result<ValidateRequest, ValidateError> {
    let root_len = <&str>::from(request.text.root_text()).len();
    match CheckedValidateRequest::try_from(ValidateRequestSchema { request }) {
        Ok(CheckedValidateRequest(valid)) => Ok(valid),
        Err(ValidateRequestSchemaError::BlankRoot) => Err(ValidateError::Refused {
            error: RefusedQuery {
                kind: RefusedKind::Syntax,
                message: RefusalMessage::from(String::from(BLANK_QUERY_MESSAGE)),
                span: QuerySpan {
                    start: ByteOffset::from(0_usize),
                    end: ByteOffset::from(root_len),
                },
                origin: Attribution::Unlocated,
            },
        }),
    }
}
