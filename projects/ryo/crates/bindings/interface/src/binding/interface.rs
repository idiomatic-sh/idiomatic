//! Neutral host-language binding contract translating authored scripts into Ryo SDK specs.

use super::errors::BindingError;
use super::types::{
    BindingAdapterId, BindingFileExtension, BindingLoadRequest, BindingMultiLoadRequest,
};
use ryo::query::{MultiFilePackSpec, QueryPackSpec};

/// Host-language binding contract producing typed Ryo SDK query specifications.
pub trait QueryBindingServicePort: Send + Sync {
    /// Return the stable lowercase adapter identifier baked into derived cache keys.
    fn adapter_id(&self) -> BindingAdapterId;

    /// Return the canonical file extension handled by this binding adapter (e.g. `.star`).
    fn file_extension(&self) -> BindingFileExtension;

    /// Evaluate Stage-1 authored query scripts into a typed [`QueryPackSpec`].
    ///
    /// # Errors
    /// Returns [`BindingError`] on malformed requests, unresolved/cyclic imports, script faults,
    /// or invalid exported query specifications.
    fn load_queries(&self, request: BindingLoadRequest) -> Result<QueryPackSpec, BindingError>;

    /// Evaluate 2-stage authored query scripts into a typed [`MultiFilePackSpec`].
    ///
    /// # Errors
    /// Returns [`BindingError`] on malformed requests, unresolved/cyclic imports, script faults,
    /// or invalid exported multi-query specifications.
    fn load_multi_queries(
        &self,
        request: BindingMultiLoadRequest,
    ) -> Result<MultiFilePackSpec, BindingError>;
}
