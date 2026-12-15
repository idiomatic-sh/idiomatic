//! Edge-side language registration methods attaching walk factories to
//! [`LanguageRegistrations`].

use crate::domain::language::errors::RegistrationError;
use crate::domain::language::types::WorkerFactories;
use core::fmt;
use instrumentation::Instruments;
use instrumentation::Off as InstrumentsOff;
use ryo_language::OrdinaryRegistration as ProviderRegistrar;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    LanguageBuild, LanguageConnection, LanguageName, LanguageNumber, NumberedWalk, ProjectEngine,
    WalkFactoryServicePort,
};
use ryo_relations::description::types::RelationName;
use ryo_ryoql::{
    QueryBundleError, QueryModuleCatalog, QueryModuleSource, QueryView, RyoQlQuery,
    query_module_catalog_try_new as build_module_catalog,
    query_module_source_try_new as build_module_source, with_modules as bind_query_modules,
};
use ryo_table::table::types::{ColumnName, ShapeColumn};

/// Ordered bundle of registered language providers passed into SDK lint, run, and validate calls.
#[derive(Clone)]
pub struct LanguageRegistrations<K: Instruments = InstrumentsOff, Words = ()> {
    /// The caller's instruments shared by language providers and query execution.
    pub(crate) kit: K,
    /// Factories retaining this bundle's instruments.
    pub(crate) workers: WorkerFactories<K, Words>,
    /// Registered language connections in registration order.
    pub(crate) connections: Vec<LanguageConnection<K>>,
}

impl<K: Instruments, Words> fmt::Debug for LanguageRegistrations<K, Words> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LanguageRegistrations))
            .field(stringify!(connections), &self.connections.len())
            .finish_non_exhaustive()
    }
}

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

/// Resolve the next zero-based ordinal before appending a language connection.
pub(super) fn registration_number(count: usize) -> Result<LanguageNumber, RegistrationError> {
    u32::try_from(count)
        .map(LanguageNumber::from)
        .map_err(|_overflow| RegistrationError::CapacityExceeded)
}

impl<K: Instruments> LanguageRegistrations<K> {
    /// Select the recorder for provider registration, validation, and all query workers.
    #[must_use = "register providers and pass this bundle to an SDK entry"]
    pub fn instrumented(
        kit: K,
    ) -> LanguageRegistrations<K, impl ryo_language::Dictionaries<Instruments = K>> {
        LanguageRegistrations {
            workers: WorkerFactories {
                dictionaries: ryo_symbols::factory::new(kit.clone()),
                trees: ryo_tree::FileTreeFactory::new(kit.clone()),
            },
            kit,
            connections: Vec::new(),
        }
    }
}

impl<K, Words> LanguageRegistrations<K, Words>
where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
{
    /// Register a linked provider using this bundle's instruments and dictionary factory.
    /// Bind the file classifier and observation context in [`ryo_language::ProjectDependencies`]
    /// with the supplied instruments. Call the provider's `factory::new` with the kit, dependencies,
    /// dictionaries and registrar. Pass any provider settings last.
    ///
    /// # Errors
    /// Returns [`RegistrationError`] for invalid fixed names, duplicate languages, conflicting
    /// named relations, or exhausted registration capacity.
    pub fn register_provider<F>(&mut self, provider: F) -> Result<LanguageNumber, RegistrationError>
    where
        F: FnOnce(
            K,
            Words,
            &mut ProviderRegistrar<ryo_language::SymbolTableService>,
        ) -> Result<LanguageConnection<K>, ryo_language::FixedNamesError>,
    {
        let connection = provider(
            self.kit.clone(),
            self.workers.dictionaries.clone(),
            &mut ProviderRegistrar(ryo_language::SymbolTableService),
        )?;
        self.push_connection(connection)
    }

    /// Register a custom walk factory and project engine built with the bundle's kit.
    ///
    /// The bundle calls `make_factory` once. Return a factory such as
    /// `|kit, words| move || MyWalk::new(kit.clone(), words.clone())` to give each reader its own walk.
    ///
    /// # Errors
    /// Returns [`RegistrationError`] for invalid fixed names, duplicate languages, conflicting
    /// named relations, or exhausted registration capacity.
    pub fn register_walk<F, P>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        make_factory: impl FnOnce(K, Words) -> F,
        make_project: impl FnOnce(K) -> P,
    ) -> Result<LanguageNumber, RegistrationError>
    where
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = K>>,
        P: ProjectEngine + 'static,
    {
        let workers = make_factory(self.kit.clone(), self.workers.dictionaries.clone());
        let mut registrar = ProviderRegistrar(ryo_language::SymbolTableService);
        let numbered = NumberedWalk::try_from((
            workers,
            self.workers.dictionaries.clone(),
            || ryo_language::LanguageRegistration::<K>::symbol_table(&registrar),
            self.kit.clone(),
        ))?;
        let project = make_project(self.kit.clone());
        let pending =
            <ProviderRegistrar<_> as ryo_language::LanguageRegistration<K>>::Pending::from((
                &mut registrar,
                name,
                build,
                numbered,
                project,
            ));
        self.push_connection(ryo_language::RegistrationServicePort::register(pending))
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
        let ordinal = registration_number(self.connections.len())?;
        self.connections.push(connection);
        Ok(ordinal)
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
