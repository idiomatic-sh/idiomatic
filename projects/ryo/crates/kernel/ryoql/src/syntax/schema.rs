//! Checked source documents for query submission.
use super::errors::QueryBundleError;
use super::service::standalone;
use super::types::{QueryModuleCatalog, QueryModuleSource, QueryText, QueryView};

/// A nonblank root and its validated, shared module catalog.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RyoQlQuery(QueryDocuments);
/// Private field storage of `RyoQlQuery`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct QueryDocuments {
    /// The root document.
    pub root: QueryModuleSource,
    /// Immutable imported documents.
    pub modules: QueryModuleCatalog,
}
impl AsRef<QueryDocuments> for RyoQlQuery {
    fn as_ref(&self) -> &QueryDocuments {
        &self.0
    }
}
impl From<QueryDocuments> for RyoQlQuery {
    fn from(value: QueryDocuments) -> Self {
        Self(value)
    }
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
        standalone(crate::program::service::spelling(&value).into())
    }
}
