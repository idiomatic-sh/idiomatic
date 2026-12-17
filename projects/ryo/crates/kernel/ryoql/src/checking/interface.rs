//! The checks of a catalog's fragments, in the order a link makes them: each fragment's step names, signature and
use crate::checking::types::FragmentChecks;
use crate::checking::types::ImportIndex;
use crate::linking::errors::LinkingError;
use crate::program::types::FragmentProgram;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QuerySourceId;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use std::collections::BTreeMap;

/// aliases, stopping at the first refused; then each fragment's import targets against the bundle's modules; then the
/// import cycles among the fragments.

/// The checks of a catalog's fragments, in the order a link makes them: each fragment's step names, signature and
pub trait CheckingServicePort: Send + Sync {
    /// The checks of a catalog's fragments, in the order a link makes them: each fragment's step names, signature and
    /// aliases, stopping at the first refused; then each fragment's import targets against the bundle's modules; then the
    /// import cycles among the fragments.
    fn fragments_checked(
        &self,
        bundle: &RyoQlQuery,
        fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
    ) -> FragmentChecks;
    /// Validate the root against previously checked fragments.
    ///
    /// # Errors
    /// Reports the first invalid declaration or call with its source location.
    fn validate_root(
        &self,
        bundle: &RyoQlQuery,
        root: &WrittenProgram,
        checks: &FragmentChecks,
    ) -> Result<ImportIndex, LinkingError>;
}
