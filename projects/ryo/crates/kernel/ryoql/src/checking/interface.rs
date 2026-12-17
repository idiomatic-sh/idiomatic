//! Validate fragment signatures, import targets and cycles in catalog order.
use crate::checking::types::{CheckedImports, ImportGraph};

use crate::linking::errors::LinkingError;
use crate::program::types::FragmentProgram;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QuerySourceId;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use std::collections::BTreeMap;

/// Validate fragment signatures, import targets and cycles in catalog order.
pub trait CheckingServicePort: Send + Sync {
    /// Validate declarations, module targets and cycles together for this bundle and root.
    ///
    /// # Errors
    /// Reports the first structural or import error in diagnostic order.
    fn fragments_checked(
        &self,
        bundle: &RyoQlQuery,
        root: &WrittenProgram,
        fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
        imports: ImportGraph,
    ) -> Result<CheckedImports, LinkingError>;
}
