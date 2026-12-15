//! Checked source documents for query submission.
use super::errors::QueryBundleError;
use super::service::standalone;
use super::types::{QueryModuleCatalog, QueryModuleSource, QueryText, QueryView};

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
        standalone(crate::program::service::spelling(&value).into())
    }
}
