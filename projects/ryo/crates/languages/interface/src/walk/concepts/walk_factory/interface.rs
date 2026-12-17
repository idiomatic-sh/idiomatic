//! Constructs independently owned file walkers with a stable grammar and configuration.
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
/// Constructs independently owned file walkers with a stable grammar and configuration.
///
/// The first instance describes the language at registration. Each opened reader
/// gets a fresh instance. Every instance must describe the same language.
pub trait WalkFactoryServicePort: Send + Sync + 'static {
    /// Concrete per-reader language implementation.
    type Worker: WalkProviderServicePort;

    /// Create a worker using the dependencies selected at the edge.
    fn worker(&self) -> Self::Worker;
}
