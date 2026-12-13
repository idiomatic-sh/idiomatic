//! Query module source and catalog construction.

use ryo_ryoql::{
    QueryBundleError, QueryModuleCatalog, QueryModuleSource, QueryView, RyoQlQuery,
    query_module_catalog_try_new as build_module_catalog,
    query_module_source_try_new as build_module_source, with_modules as bind_query_modules,
};

/// Validates and builds one RyoQL module source document from its identifier and body text.
///
/// # Errors
///
/// Returns [`QueryBundleError`] when `id` is blank.
pub fn query_module_source_try_new(
    id: QueryView<'_>,
    text: QueryView<'_>,
) -> Result<QueryModuleSource, QueryBundleError> {
    build_module_source(id, text)
}

/// Indexes RyoQL module sources into a deduplicated [`QueryModuleCatalog`].
///
/// # Errors
///
/// Returns [`QueryBundleError`] when two sources share the same identifier.
pub fn query_module_catalog_try_new(
    sources: impl IntoIterator<Item = QueryModuleSource>,
) -> Result<QueryModuleCatalog, QueryBundleError> {
    build_module_catalog(sources)
}

/// Binds a nonblank root RyoQL query to a validated [`QueryModuleCatalog`].
///
/// # Errors
///
/// Returns [`QueryBundleError`] when `id` or `text` is blank or `id` collides with `catalog`.
pub fn with_modules(
    id: QueryView<'_>,
    text: QueryView<'_>,
    catalog: &QueryModuleCatalog,
) -> Result<RyoQlQuery, QueryBundleError> {
    bind_query_modules(id, text, catalog)
}
