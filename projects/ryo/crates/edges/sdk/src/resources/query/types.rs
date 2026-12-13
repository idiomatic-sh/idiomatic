//! Edge-side language registration methods attaching `WalkUseCase` providers to
//! [`LanguageRegistrations`].

use crate::domain::language::errors::RegistrationError;
use crate::domain::language::types::LanguageRegistrations;
use instrumentation::Instruments;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    LanguageBuild, LanguageConnection, LanguageName, LanguageNumber, LanguageRegistration,
    NumberedWalk, ProjectEngine,
};
use ryo_relations::RelationName;
use ryo_ryoql::{
    QueryBundleError, QueryModuleCatalog, QueryModuleSource, QueryView, RyoQlQuery,
    query_module_catalog_try_new as build_module_catalog,
    query_module_source_try_new as build_module_source, with_modules as bind_query_modules,
};
use ryo_table::{ColumnName, ShapeColumn};
use std::sync::Arc;

/// Extracts the column schema of a [`ryo_language::FileRelation`] for conflict comparison.
fn relation_columns(relation: &ryo_language::FileRelation) -> Vec<ShapeColumn> {
    relation
        .columns
        .iter()
        .map(|col| ShapeColumn {
            name: ColumnName::from(String::from(<&str>::from(col.name))),
            kind: col.kind,
        })
        .collect()
}

impl<K: Instruments> LanguageRegistrations<K> {
    /// Registers one language whose `NumberedWalk` uses this bundle's exact measurement kit `K`.
    ///
    /// # Errors
    ///
    /// Returns [`RegistrationError`] if `name` is already registered, if any named relation
    /// conflicts in columns with an earlier language, or if registration capacity is exceeded.
    pub fn register_walk<W, P, D>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, K, D>,
        project: P,
    ) -> Result<LanguageNumber, RegistrationError>
    where
        W: WalkUseCase<Instruments = K>,
        D: ryo_language::Dictionaries<Instruments = K>,
        P: ProjectEngine + 'static,
    {
        self.push_connection(walk.into_connection(name, build, project))
    }

    /// Consumes the bundle and returns a shared immutable slice of its registered connections.
    #[must_use = "share the registered language connections across openers and language ports"]
    pub(crate) fn into_shared(self) -> Arc<[LanguageConnection<K>]> {
        Arc::from(self.connections)
    }

    /// Validates uniqueness and named-relation compatibility before appending a new connection.
    fn push_connection(
        &mut self,
        connection: LanguageConnection<K>,
    ) -> Result<LanguageNumber, RegistrationError> {
        if self
            .connections
            .iter()
            .any(|existing| existing.name() == connection.name())
        {
            return Err(RegistrationError::DuplicateLanguage {
                name: connection.name().clone(),
            });
        }
        let incoming_named = connection.walk().named_declarations();
        for incoming in incoming_named {
            let incoming_name = RelationName::from(String::from(<&str>::from(incoming.name)));
            let incoming_cols = relation_columns(incoming);
            for existing in &self.connections {
                for existing_rel in existing.walk().named_declarations() {
                    let existing_name =
                        RelationName::from(String::from(<&str>::from(existing_rel.name)));
                    if existing_name == incoming_name
                        && relation_columns(existing_rel) != incoming_cols
                    {
                        return Err(RegistrationError::ConflictingNamedRelation {
                            relation: incoming_name,
                            existing_language: existing.name().clone(),
                            conflicting_language: connection.name().clone(),
                        });
                    }
                }
            }
        }
        let raw = u32::try_from(self.connections.len())
            .map_err(|_overflow| RegistrationError::CapacityExceeded)?;
        let ordinal = LanguageNumber::from(raw);
        self.connections.push(connection);
        Ok(ordinal)
    }
}

impl<K: Instruments> LanguageRegistration<K> for LanguageRegistrations<K> {
    type Registered = Result<LanguageNumber, RegistrationError>;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, K, D>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = K>,
        D: ryo_language::Dictionaries<Instruments = K>,
        P: ProjectEngine + 'static,
    {
        self.push_connection(walk.into_connection(name, build, project))
    }
}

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
