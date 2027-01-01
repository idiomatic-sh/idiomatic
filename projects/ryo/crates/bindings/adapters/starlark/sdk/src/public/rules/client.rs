//! Public client trait loading authored Starlark scripts into typed Ryo rules.

use super::errors::Error;
use super::types::Request;
use ryo::query::Rule;

/// Public client translating authored Starlark `.star` query scripts into typed [`Rule`]s.
pub trait Client: Send + Sync {
    /// Validate and evaluate `request` into ordered typed [`Rule`] definitions.
    ///
    /// # Errors
    /// Returns [`Error`] on malformed requests, unresolved/cyclic imports, script faults,
    /// or invalid exported query specifications.
    fn load(&self, request: Request) -> Result<Vec<Rule>, Error>;
}

/// Optional instrumentation input capability constructing a [`Client`] wired to a caller-supplied kit.
#[cfg(feature = "instrumentation")]
pub trait Recorder {
    /// Construct a Starlark rule-loading [`Client`] recording to `self`.
    fn build_client(self) -> impl Client;
}
