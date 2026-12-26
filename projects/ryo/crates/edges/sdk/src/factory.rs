//! Bind caller-selected workflows and register caller-selected language providers.

use crate::resources::query::run::composition as run_composition;
use crate::resources::query::run::interface::RunEntryServicePort;
use crate::resources::query::run::types::{ProviderDescriptor, ProviderRegistry};
use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Construct the SDK query-execution entry from a caller-selected query workflow.
#[must_use = "use the query entry to execute structural batches"]
pub fn new(operation: impl QueryUseCase) -> impl RunEntryServicePort {
    run_composition::build(operation)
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
    pub const fn new() -> Self {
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

    /// Construct the plain SDK query-execution entry with `instrumentation::Off`.
    #[must_use = "use the query entry to execute structural batches"]
    pub fn build_runner(&self, engine: impl ExecuteServicePort) -> impl RunEntryServicePort {
        let workflow = ryo_query::factory::new(engine, Off);
        run_composition::build(workflow)
    }
}
