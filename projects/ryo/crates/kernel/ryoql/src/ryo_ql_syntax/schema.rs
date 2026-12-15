//! Checked source documents for query submission.
use super::errors::QueryBundleError;
use super::service::standalone;
use super::types::{QueryModuleCatalog, QueryModuleSource, QueryText, QueryView};

/// A source identifier checked for both imported modules and directly supplied documents.
pub(crate) struct CheckedSourceId(super::types::QuerySourceId);

impl From<CheckedSourceId> for super::types::QuerySourceId {
    fn from(id: CheckedSourceId) -> Self {
        id.0
    }
}

impl TryFrom<QueryView<'_>> for CheckedSourceId {
    type Error = QueryBundleError;

    fn try_from(value: QueryView<'_>) -> Result<Self, Self::Error> {
        if <&str>::from(value).trim().is_empty() {
            return Err(QueryBundleError::BlankSourceId);
        }
        Ok(Self(value.into()))
    }
}

/// A nonblank root and its validated, shared module catalog.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RyoQlQuery {
    /// The root document.
    pub(crate) root: QueryModuleSource,
    /// Immutable imported documents.
    pub(crate) modules: QueryModuleCatalog,
}

impl TryFrom<QueryView<'_>> for RyoQlQuery {
    type Error = QueryBundleError;
    fn try_from(value: QueryView<'_>) -> Result<Self, Self::Error> {
        standalone(value)
    }
}
impl TryFrom<QueryText> for RyoQlQuery {
    type Error = QueryBundleError;
    fn try_from(value: QueryText) -> Result<Self, Self::Error> {
        standalone(value.as_ref().into())
    }
}
