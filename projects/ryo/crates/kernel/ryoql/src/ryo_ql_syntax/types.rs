//! Values crossing the syntax boundary.
pub use super::schema::RyoQlQuery;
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

use crate::query_tokens::types::SourceBytes;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Named source bytes of a checked module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModuleSource {
    /// Name used in query diagnostics.
    pub(crate) id: QuerySourceId,
    /// Complete unmodified UTF-8 source bytes.
    pub(crate) text: SourceBytes,
}
/// Deterministic 256-bit SHA-256 content digest computed once when a catalog is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CatalogDigest(pub [u64; 4]);

/// Immutable module set shared across roots.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModuleCatalog {
    /// Ordered module set with precomputed content digest.
    pub(crate) index: ModuleIndex,
}
/// Private field storage of `QueryModuleCatalog`.
#[derive(Clone, Debug)]
pub(crate) struct ModuleIndex {
    /// Immutable ordered modules keyed by source id.
    pub modules: Arc<BTreeMap<QuerySourceId, QueryModuleSource>>,
    /// Precomputed deterministic content digest for O(1) hashing and fast-path inequality.
    pub digest: CatalogDigest,
}
/// Shared identity used to group rules against exactly the same immutable catalog.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CatalogIdentity(pub(crate) QueryModuleCatalog);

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
