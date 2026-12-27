//! Public SDK factories binding sealed compiled queries, providers, and caller-selected instrumentation.

use crate::resources::query::run::compile::{CompiledMultiFileQuery, CompiledQuery};
use crate::resources::query::run::composition as run_composition;
use crate::resources::query::run::interface::{MultiFileRunEntryServicePort, RunEntryServicePort};
use crate::resources::query::run::types::{
    MultiFileRunConfig, ProviderDescriptor, ProviderRegistry, RunConfig,
};
use instrumentation::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct the SDK query-execution entry from a sealed [`CompiledQuery`] and caller-selected [`RunConfig`].
#[must_use = "use the query entry to execute structural batches"]
pub fn new<P, I>(program: CompiledQuery<P>, config: RunConfig<I>) -> impl RunEntryServicePort
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    run_composition::build_compiled(program, config)
}

/// Append a batch of caller-built provider descriptors onto `registry`.
fn append_connections(
    mut registry: ProviderRegistry,
    incoming: Vec<ProviderDescriptor>,
) -> ProviderRegistry {
    registry.providers.extend(incoming);
    registry
}

impl ProviderRegistry {
    /// Create an empty language provider registry.
    #[must_use = "register providers or build an SDK entry from the registry"]
    pub const fn empty() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    /// Register one caller-selected language provider descriptor.
    #[must_use = "keep the updated provider registry"]
    pub fn with_provider(mut self, provider: ProviderDescriptor) -> Self {
        self.providers.push(provider);
        self
    }

    /// Register a batch of caller-built language provider connections once.
    ///
    /// # Errors
    /// Propagates any error returned by the caller's connection builder.
    pub fn with_connections<B, E>(self, build: B) -> Result<Self, E>
    where
        B: FnOnce() -> Result<Vec<ProviderDescriptor>, E>,
    {
        let batch = build()?;
        Ok(append_connections(self, batch))
    }

    /// Construct a sealed single-file / parallel / warm-cached SDK runner with caller-selected [`RunConfig`].
    #[must_use = "use the query entry to execute structural batches"]
    pub fn build_runner<P, I>(
        &self,
        program: CompiledQuery<P>,
        config: RunConfig<I>,
    ) -> impl RunEntryServicePort + use<P, I>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
    {
        run_composition::build_compiled(program, config)
    }

    /// Construct a sealed 2-stage multi-file SDK runner with caller-selected [`MultiFileRunConfig`].
    #[must_use = "use the multi-file runner to execute Stage-1 matches/extracts and Stage-2 comparisons"]
    pub fn build_multi_file_runner<P, I>(
        &self,
        program: CompiledMultiFileQuery<P>,
        config: MultiFileRunConfig<I>,
    ) -> impl MultiFileRunEntryServicePort + use<P, I>
    where
        P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
        I: Instruments,
    {
        run_composition::build_compiled_multi_file(program, config)
    }
}
