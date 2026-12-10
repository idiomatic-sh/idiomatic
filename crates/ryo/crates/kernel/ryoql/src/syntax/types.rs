//! Values crossing the syntax boundary.
pub use crate::program::types::{
    FragmentContract, FragmentContractInput, FragmentInput, FragmentProgram, FragmentReturn,
    ImportDeclaration, LetStep, ParameterDeclaration, ParsedQueryBundle, RelationSignature,
    SignatureColumn, WrittenEmit, WrittenObservation, WrittenProgram,
};
pub use crate::query_syntax::types::{
    Argument, ArgumentValue, Call, ColumnReference, Columns, Condition, Expression, Filter, Join,
    JoinKey, Joining, QuerySource, Renaming, Select, SelectColumn, SelectedValue, SourceReference,
    WrittenApplied, WrittenFunction, WrittenOperand, WrittenTest,
};
pub use crate::query_tokens::types::{
    ArgumentName, ByteOffset, OperationName, QuerySourceId, QuerySpan, QueryText, QueryTrace,
    QueryView, StepIdentity, StepSpelling, TypeName, WordText, WrittenLiteral, WrittenName,
    WrittenParameter, WrittenRelation,
};
pub use crate::query_tokens::types::{
    Attribution, Linking, QueryOrigin, QueryTraceSite, StepIdentified, StepName,
};
use std::{collections::BTreeMap, sync::Arc};
/// Named source bytes of a checked module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModuleSource(SourceDocument);
/// Private field storage of `QueryModuleSource`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SourceDocument {
    /// Name used in query diagnostics.
    pub id: QuerySourceId,
    /// Complete unmodified UTF-8 source bytes.
    pub text: crate::query_tokens::types::SourceBytes,
}
impl AsRef<SourceDocument> for QueryModuleSource {
    fn as_ref(&self) -> &SourceDocument {
        &self.0
    }
}
impl From<SourceDocument> for QueryModuleSource {
    fn from(value: SourceDocument) -> Self {
        Self(value)
    }
}

/// Deterministic 256-bit SHA-256 content digest computed once when a catalog is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CatalogDigest(pub [u64; 4]);

/// Immutable module set shared across roots.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModuleCatalog(ModuleIndex);
/// Private field storage of `QueryModuleCatalog`.
#[derive(Clone, Debug)]
pub(crate) struct ModuleIndex {
    /// Immutable ordered modules keyed by source id.
    pub modules: Arc<BTreeMap<QuerySourceId, QueryModuleSource>>,
    /// Precomputed deterministic content digest for O(1) hashing and fast-path inequality.
    pub digest: CatalogDigest,
}
impl AsRef<ModuleIndex> for QueryModuleCatalog {
    fn as_ref(&self) -> &ModuleIndex {
        &self.0
    }
}
impl From<ModuleIndex> for QueryModuleCatalog {
    fn from(value: ModuleIndex) -> Self {
        Self(value)
    }
}

/// Shared identity used to group rules against exactly the same immutable catalog.
#[derive(Clone, Debug)]
pub struct CatalogIdentity(IdentityIndex);
/// Private field storage of `CatalogIdentity`.
#[derive(Clone, Debug)]
pub(crate) struct IdentityIndex(pub QueryModuleCatalog);
impl AsRef<IdentityIndex> for CatalogIdentity {
    fn as_ref(&self) -> &IdentityIndex {
        &self.0
    }
}
impl From<IdentityIndex> for CatalogIdentity {
    fn from(value: IdentityIndex) -> Self {
        Self(value)
    }
}

/// Whether a catalog supplies any module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogContent {
    /// No modules.
    Empty,
    /// Contains at least one module.
    Modules,
}
/// Borrowed named document in the catalog.
#[derive(Debug)]
pub struct CatalogSource<'a> {
    /// Catalog key.
    pub id: &'a QuerySourceId,
    /// Original UTF-8 bytes.
    pub text: QueryView<'a>,
    /// Source identifier.
    pub name: &'a QuerySourceId,
}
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

/// What a parameter holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParameterType {
    /// A yes or no.
    Flag,
    /// A whole number.
    Number,
    /// Text: a string, a path or a glob.
    Text,
    /// A list or a set of numbers.
    Numbers,
    /// A list or a set of text.
    Texts,
    /// A list of sets of text: the sets in order.
    TextSets,
    /// A list of tables of text, each a row: `list<table>`.
    Tables,
}
