//! A nonblank module target resolved from an import.
use super::errors::LinkingError;

use crate::linking::types::ImportSource;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryView;
use crate::ryo_ql_syntax::schema::CheckedSourceId;
/// Validated module reference.
pub(crate) struct ResolvedImport(pub QuerySourceId);
/// Resolves the target module identifier written by an import.
impl TryFrom<ImportSource<'_>> for ResolvedImport {
    type Error = LinkingError;
    fn try_from(ImportSource { source, import }: ImportSource<'_>) -> Result<Self, LinkingError> {
        let module = QueryView::from(import.module.as_ref());
        CheckedSourceId::try_from(module)
            .map(|id| Self(QuerySourceId::from(*id.as_ref())))
            .map_err(|error| {
                LinkFailure::from(LinkRefusal {
                    source_id: source,
                    span: import.span,
                    trace: &[],
                    message: format!("invalid module id: {error}"),
                })
                .0
            })
    }
}
