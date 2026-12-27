//! Public SDK factories binding sealed compiled queries, providers, and caller-selected instrumentation.

use crate::resources::query::run::compile::{CompiledMultiFileQuery, CompiledQuery};
use crate::resources::query::run::composition as run_composition;
use crate::resources::query::run::errors::RunError;
use crate::resources::query::run::interface::{
    MultiFileRunEntryServicePort, StreamRunEntryServicePort,
};
use crate::resources::query::run::types::{
    MultiFileRunConfig, ProviderDescriptor, ProviderRegistry, RunConfig,
};
use instrumentation::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct the SDK query-execution entry from a sealed [`CompiledQuery`] and caller-selected [`RunConfig`].
#[must_use = "use the query entry to execute structural batches"]
pub fn new<P, I>(program: CompiledQuery<P>, config: RunConfig<I>) -> impl StreamRunEntryServicePort
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    run_composition::build_compiled(program, config)
}

/// Construct the SDK 2-stage multi-file entry from a sealed [`CompiledMultiFileQuery`] and caller-selected [`MultiFileRunConfig`].
#[must_use = "use the multi-file entry to execute Stage-1 matches/extracts and Stage-2 comparisons"]
pub fn new_multi_file<P, I>(
    program: CompiledMultiFileQuery<P>,
    config: MultiFileRunConfig<I>,
) -> impl MultiFileRunEntryServicePort
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    run_composition::build_compiled_multi_file(program, config)
}

/// Validate and insert one [`ProviderDescriptor`] into `registry`, rejecting blank or duplicate names.
fn insert_descriptor(
    registry: &mut ProviderRegistry,
    provider: ProviderDescriptor,
) -> Result<(), RunError> {
    if provider.name.0.trim().is_empty() {
        return Err(RunError::InvalidSpec(String::from(
            "provider descriptor name must not be blank",
        )));
    }
    if registry
        .providers
        .iter()
        .any(|existing| existing.name == provider.name)
    {
        return Err(RunError::InvalidSpec(String::from(
            "duplicate provider descriptor name",
        )));
    }
    registry.providers.push(provider);
    Ok(())
}

/// Validate and append a batch of caller-built provider descriptors onto `registry`.
fn append_connections(
    mut registry: ProviderRegistry,
    incoming: Vec<ProviderDescriptor>,
) -> Result<ProviderRegistry, RunError> {
    registry.providers.reserve(incoming.len());
    for descriptor in incoming {
        insert_descriptor(&mut registry, descriptor)?;
    }
    Ok(registry)
}

impl ProviderRegistry {
    /// Create an empty language provider registry.
    #[must_use = "register providers or build an SDK entry from the registry"]
    pub const fn empty() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    /// Register one caller-selected language provider descriptor, rejecting blank or duplicate names.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] when `provider.name` is blank or already registered.
    pub fn with_provider(mut self, provider: ProviderDescriptor) -> Result<Self, RunError> {
        insert_descriptor(&mut self, provider)?;
        Ok(self)
    }

    /// Register a batch of caller-built language provider connections once, rejecting blank or duplicate names.
    ///
    /// # Errors
    /// Propagates any error returned by `make`, or returns [`RunError::InvalidSpec`] when any
    /// descriptor name is blank or duplicates an existing or earlier entry.
    pub fn with_connections<B>(self, make: B) -> Result<Self, RunError>
    where
        B: FnOnce() -> Result<Vec<ProviderDescriptor>, RunError>,
    {
        let batch = make()?;
        append_connections(self, batch)
    }

    /// Verify that `descriptor` has been explicitly registered in this registry.
    fn require_registered(&self, descriptor: &ProviderDescriptor) -> Result<(), RunError> {
        if self
            .providers
            .iter()
            .any(|registered| registered.name == descriptor.name)
        {
            Ok(())
        } else {
            Err(RunError::InvalidSpec(String::from(
                "compiled query provider is not registered in ProviderRegistry",
            )))
        }
    }

    /// Construct a sealed single-file / parallel / streaming / warm-cached SDK runner with caller-selected [`RunConfig`].
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] when `program`'s bound provider is not registered in `self`.
    pub fn build_runner<P, I>(
        &self,
        program: CompiledQuery<P>,
        config: RunConfig<I>,
    ) -> Result<impl StreamRunEntryServicePort + use<P, I>, RunError>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
    {
        self.require_registered(&program.provider_descriptor())?;
        Ok(run_composition::build_compiled(program, config))
    }

    /// Construct a sealed 2-stage multi-file SDK runner with caller-selected [`MultiFileRunConfig`].
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] when `program`'s bound provider is not registered in `self`.
    pub fn build_multi_file_runner<P, I>(
        &self,
        program: CompiledMultiFileQuery<P>,
        config: MultiFileRunConfig<I>,
    ) -> Result<impl MultiFileRunEntryServicePort + use<P, I>, RunError>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
    {
        self.require_registered(&program.provider_descriptor())?;
        Ok(run_composition::build_compiled_multi_file(program, config))
    }
}
