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
pub(crate) fn spelling(value: &impl AsRef<OwnedSpelling>) -> BorrowedSpelling<'_> {
    &value.as_ref().0
}
/// Transfer already owned source bytes into their final nominal query field.
pub(crate) fn owned<T>(bytes: TokenBytes) -> T
where
    T: From<OwnedSpelling>,
{
    T::from(OwnedSpelling(bytes))
}

use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::{QueryTrace, SourceBytes, TraceSites};
use crate::syntax::types::{
    CatalogDigest, CatalogIdentity, IdentityIndex, ModuleIndex, QueryDocuments, QueryModuleCatalog,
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
impl PartialEq for ModuleIndex {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest && self.modules == other.modules
    }
}
impl Eq for ModuleIndex {}
impl PartialOrd for ModuleIndex {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ModuleIndex {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.modules.cmp(&other.modules)
    }
}
impl std::hash::Hash for ModuleIndex {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        state.write_u64(self.digest.0);
    }
}
impl PartialEq for CatalogIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref().0 == other.as_ref().0
    }
}
impl Eq for CatalogIdentity {}
impl std::hash::Hash for CatalogIdentity {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        state.write_u64(self.as_ref().0.as_ref().digest.0);
    }
}
impl std::fmt::Display for RyoQlQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().root.as_ref().text.0)
    }
}
/// Compute a deterministic 64-bit length-delimited FNV-1a digest over ordered catalog modules.
fn catalog_digest(modules: &BTreeMap<QuerySourceId, QueryModuleSource>) -> CatalogDigest {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = FNV_OFFSET_BASIS;
    for (id, source) in modules {
        for piece in [id.as_ref().0.as_bytes(), source.as_ref().text.0.as_bytes()] {
            let len = u64::try_from(piece.len()).unwrap_or(u64::MAX);
            for byte in len.to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
            for &byte in piece {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
        }
    }
    CatalogDigest(hash)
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
    let digest = catalog_digest(&value);
    ModuleIndex {
        modules: Arc::new(value),
        digest,
    }
    .into()
}
/// Lend indexed source documents.
pub(crate) fn indexed(value: &QueryModuleCatalog) -> &BTreeMap<QuerySourceId, QueryModuleSource> {
    &value.as_ref().modules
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

use crate::check::errors::CheckError;
use crate::check::types::{
    ObservationBindingName, ObservationName, RefusalMessage, RefusedKind, RefusedQuery,
};
use crate::query_tokens::types::{Attribution, OwnedSpelling, QuerySpan};

impl std::fmt::Display for RefusalMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().0)
    }
}
impl From<String> for ObservationBindingName {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<ObservationBindingName> for String {
    fn from(value: ObservationBindingName) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<String> for RefusalMessage {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<RefusalMessage> for String {
    fn from(value: RefusalMessage) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<String> for ObservationName {
    fn from(value: String) -> Self {
        Self::from(OwnedSpelling(value.into_boxed_str()))
    }
}
impl From<ObservationName> for String {
    fn from(value: ObservationName) -> Self {
        OwnedSpelling::from(value).0.into_string()
    }
}
impl From<CheckError> for RefusedQuery {
    fn from(value: CheckError) -> Self {
        let (kind, message, span) = match value {
            CheckError::Located { origin, error } => {
                let mut refusal = Self::from(*error);
                if refusal.origin == Attribution::Unlocated {
                    refusal.origin = Attribution::Located(origin);
                }
                return refusal;
            }
            CheckError::ObservationInputs { message } => (
                RefusedKind::Invalid,
                message,
                QuerySpan {
                    start: 0.into(),
                    end: 0.into(),
                },
            ),
            CheckError::Invalid { message, span } => (RefusedKind::Invalid, message, span),
            CheckError::Syntax { message, span } => (RefusedKind::Syntax, message, span),
            CheckError::Type { message, span } => (RefusedKind::Type, message, span),
            CheckError::UnknownRelation { name, span } => (
                RefusedKind::UnknownRelation,
                String::from(name).into(),
                span,
            ),
        };
        Self {
            kind,
            message,
            span,
            origin: Attribution::Unlocated,
        }
    }
}
impl std::fmt::Display for RefusedQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = &self.message;
        match self.kind {
            RefusedKind::Syntax => write!(f, "{message} at byte {}", usize::from(self.span.start)),
            RefusedKind::UnknownRelation => write!(f, "no relation named `{message}`"),
            RefusedKind::Invalid | RefusedKind::Type => write!(f, "{message}"),
        }
    }
}
