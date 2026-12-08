//! Step identity and source document checks.
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::{QuerySourceId, QueryView, StepIdentity};
use crate::syntax::errors::QueryBundleError;
/// The identity linking assigned to a step name, when it has one.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn identity_of(identified: StepIdentified) -> Option<StepIdentity> {
    match identified {
        StepIdentified::Assigned(identity) => Some(identity),
        StepIdentified::Unassigned => None,
    }
}

/// The step-name state for an identity that may not be assigned yet.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn identified(identity: Option<StepIdentity>) -> StepIdentified {
    match identity {
        Some(identity) => StepIdentified::Assigned(identity),
        None => StepIdentified::Unassigned,
    }
}
/// Retain a nonblank source identifier for diagnostic attribution.
pub(crate) fn source_id(id: QueryView<'_>) -> Result<QuerySourceId, QueryBundleError> {
    if <&str>::from(id).trim().is_empty() {
        Err(QueryBundleError::BlankSourceId)
    } else {
        Ok(id.into())
    }
}

/// Exact borrowed UTF-8 slice lent from the private lexeme storage.
type BorrowedSpelling<'a> = &'a str;
/// Unshared token bytes handed directly to the nominal owner by the lexer.
type TokenBytes = Box<str>;
/// Borrow a nominal query spelling without exposing its owned representation to callers.
pub(crate) fn spelling(
    value: &impl AsRef<crate::query_tokens::types::OwnedSpelling>,
) -> BorrowedSpelling<'_> {
    &value.as_ref().0
}
/// Transfer already owned source bytes into their final nominal query field.
pub(crate) fn owned<T>(bytes: TokenBytes) -> T
where
    T: From<crate::query_tokens::types::OwnedSpelling>,
{
    T::from(crate::query_tokens::types::OwnedSpelling(bytes))
}

use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::{QueryTrace, SourceBytes, TraceSites};
use crate::syntax::types::{
    CatalogIdentity, IdentityIndex, ModuleIndex, QueryDocuments, QueryModuleCatalog,
    QueryModuleSource, RyoQlQuery, SourceDocument,
};
use std::collections::BTreeMap;
use std::sync::Arc;

impl From<Vec<QueryTraceSite>> for QueryTrace {
    fn from(sites: Vec<QueryTraceSite>) -> Self {
        TraceSites(sites.into()).into()
    }
}
impl From<QueryView<'_>> for QuerySourceId {
    fn from(view: QueryView<'_>) -> Self {
        SourceBytes(<&str>::from(view).into()).into()
    }
}
impl std::fmt::Display for QuerySourceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().0)
    }
}
impl PartialEq for CatalogIdentity {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.as_ref().0.as_ref().0, &other.as_ref().0.as_ref().0)
    }
}
impl Eq for CatalogIdentity {}
impl std::hash::Hash for CatalogIdentity {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        Arc::as_ptr(&self.as_ref().0.as_ref().0).hash(state);
    }
}
impl std::fmt::Display for RyoQlQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().root.as_ref().text.0)
    }
}
/// Preserve the shared trace allocation across linked origin records.
pub(crate) fn shared_trace(value: Arc<[QueryTraceSite]>) -> QueryTrace {
    TraceSites(value).into()
}
/// Lend the original import sites.
pub(crate) fn trace_sites(value: &QueryTrace) -> &[QueryTraceSite] {
    &value.as_ref().0
}
/// Lend source identity bytes without allocating.
pub(crate) fn source_text(value: &QuerySourceId) -> QueryView<'_> {
    value.as_ref().0.as_ref().into()
}
/// Create the shared index after validating document identities.
pub(crate) fn pack_catalog(
    value: BTreeMap<QuerySourceId, QueryModuleSource>,
) -> QueryModuleCatalog {
    ModuleIndex(Arc::new(value)).into()
}
/// Lend indexed source documents.
pub(crate) fn indexed(value: &QueryModuleCatalog) -> &BTreeMap<QuerySourceId, QueryModuleSource> {
    &value.as_ref().0
}
/// Construct the identity of this catalog allocation.
pub(crate) fn catalog_identity(value: QueryModuleCatalog) -> CatalogIdentity {
    IdentityIndex(value).into()
}
/// Assemble validated source identity and original bytes.
pub(crate) fn document(id: QuerySourceId, text: QueryView<'_>) -> QueryModuleSource {
    SourceDocument {
        id,
        text: SourceBytes(<&str>::from(text).into()),
    }
    .into()
}
/// Lend a document's identity.
pub(crate) fn document_id(source: &QueryModuleSource) -> &QuerySourceId {
    &source.as_ref().id
}
/// Lend a document's original bytes.
pub(crate) fn document_text(source: &QueryModuleSource) -> QueryView<'_> {
    source.as_ref().text.0.as_ref().into()
}
/// Assemble a validated root and catalog.
pub(crate) fn bundle(root: QueryModuleSource, modules: QueryModuleCatalog) -> RyoQlQuery {
    QueryDocuments { root, modules }.into()
}
/// Lend the named root.
pub(crate) fn root_document(value: &RyoQlQuery) -> &QueryModuleSource {
    &value.as_ref().root
}
/// Lend the existing shared catalog.
pub(crate) fn bundle_modules(value: &RyoQlQuery) -> &QueryModuleCatalog {
    &value.as_ref().modules
}
