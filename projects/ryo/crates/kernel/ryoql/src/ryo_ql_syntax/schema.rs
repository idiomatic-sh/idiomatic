//! Checked source documents for query submission.
use super::errors::QueryBundleError;
use super::types::ModuleText;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryText;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::SourceBytes;
use std::collections::BTreeMap;
use std::collections::btree_map::Iter;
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

/// Unchecked root and validated imports.
#[derive(Debug)]
pub struct QueryBundle<'a> {
    /// Logical identifier.
    pub id: QueryView<'a>,
    /// Original document bytes.
    pub text: QueryView<'a>,
    /// Shared imports.
    pub catalog: &'a QueryModuleCatalog,
}
/// Borrowed iteration in module identifier order.
#[derive(Debug)]
pub struct CatalogSources<'a>(pub(crate) Iter<'a, QuerySourceId, QueryModuleSource>);
/// A source identifier checked for both imported modules and directly supplied documents.
pub(crate) struct CheckedSourceId<'a>(QueryView<'a>);

impl<'a> AsRef<QueryView<'a>> for CheckedSourceId<'a> {
    fn as_ref(&self) -> &QueryView<'a> {
        &self.0
    }
}

impl<'a> TryFrom<QueryView<'a>> for CheckedSourceId<'a> {
    type Error = QueryBundleError;

    fn try_from(value: QueryView<'a>) -> Result<Self, Self::Error> {
        if <&str>::from(value).trim().is_empty() {
            return Err(QueryBundleError::BlankSourceId);
        }
        Ok(Self(value))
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
        if <&str>::from(value).trim().is_empty() {
            return Err(QueryBundleError::BlankQuery);
        }
        Ok(Self {
            root: QueryModuleSource {
                id: QueryView::from(super::constants::STANDALONE_SOURCE).into(),
                text: SourceBytes(<&str>::from(value).into()),
            },
            modules: QueryModuleCatalog {
                index: BTreeMap::new().into(),
            },
        })
    }
}
impl TryFrom<QueryText> for RyoQlQuery {
    type Error = QueryBundleError;
    fn try_from(value: QueryText) -> Result<Self, Self::Error> {
        Self::try_from(QueryView::from(value.as_ref()))
    }
}

impl TryFrom<ModuleText<'_>> for QueryModuleSource {
    type Error = QueryBundleError;
    fn try_from(ModuleText { id, text }: ModuleText<'_>) -> Result<Self, Self::Error> {
        Ok(Self {
            id: QuerySourceId::from(*CheckedSourceId::try_from(id)?.as_ref()),
            text: SourceBytes(<&str>::from(text).into()),
        })
    }
}
impl TryFrom<Vec<QueryModuleSource>> for QueryModuleCatalog {
    type Error = QueryBundleError;
    fn try_from(sources: Vec<QueryModuleSource>) -> Result<Self, Self::Error> {
        let mut indexed = BTreeMap::new();
        for source in sources {
            let id = source.id.clone();
            if indexed.insert(id.clone(), source).is_some() {
                return Err(QueryBundleError::DuplicateSourceId { id });
            }
        }
        Ok(Self {
            index: indexed.into(),
        })
    }
}
impl TryFrom<QueryBundle<'_>> for RyoQlQuery {
    type Error = QueryBundleError;
    fn try_from(QueryBundle { id, text, catalog }: QueryBundle<'_>) -> Result<Self, Self::Error> {
        if <&str>::from(text).trim().is_empty() {
            return Err(QueryBundleError::BlankRootText);
        }
        let root = QueryModuleSource::try_from(ModuleText { id, text })?;
        if catalog.index.modules.contains_key(&root.id) {
            return Err(QueryBundleError::DuplicateSourceId { id: root.id });
        }
        Ok(Self {
            root,
            modules: catalog.clone(),
        })
    }
}
impl<'a> From<&'a RyoQlQuery> for QueryView<'a> {
    fn from(query: &'a RyoQlQuery) -> Self {
        (&query.root).into()
    }
}
impl<'a> From<&'a RyoQlQuery> for &'a QuerySourceId {
    fn from(query: &'a RyoQlQuery) -> Self {
        &query.root.id
    }
}
impl<'a> From<&'a RyoQlQuery> for &'a QueryModuleCatalog {
    fn from(query: &'a RyoQlQuery) -> Self {
        &query.modules
    }
}
impl From<&QueryModuleCatalog> for CatalogIdentity {
    fn from(catalog: &QueryModuleCatalog) -> Self {
        Self(catalog.clone())
    }
}
impl From<&QueryModuleCatalog> for CatalogContent {
    fn from(catalog: &QueryModuleCatalog) -> Self {
        if catalog.index.modules.is_empty() {
            Self::Empty
        } else {
            Self::Modules
        }
    }
}
impl<'a> IntoIterator for &'a QueryModuleCatalog {
    type Item = CatalogSource<'a>;
    type IntoIter = CatalogSources<'a>;
    fn into_iter(self) -> Self::IntoIter {
        CatalogSources(self.index.modules.iter())
    }
}
impl<'a> Iterator for CatalogSources<'a> {
    type Item = CatalogSource<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(id, source)| CatalogSource {
            id,
            name: &source.id,
            text: source.into(),
        })
    }
}
