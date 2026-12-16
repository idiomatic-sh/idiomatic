//! A prepared step remains valid when the worker replaces its cache entry.
use crate::kernel_prepare::types::PreparedStep;
use std::sync::Arc;

/// A share of one immutable prepared operation.
#[derive(Clone, Debug)]
pub struct RecipeHandle(pub(in crate::run::concepts) Arc<PreparedStep>);

impl From<PreparedStep> for RecipeHandle {
    fn from(step: PreparedStep) -> Self {
        Self(Arc::new(step))
    }
}
impl AsRef<PreparedStep> for RecipeHandle {
    fn as_ref(&self) -> &PreparedStep {
        self.0.as_ref()
    }
}

/// A miss asks the driver to prepare the operation with this worker's inputs.
#[derive(Debug)]
pub enum RecipeLookup {
    /// The recipe already belongs to the graph or this worker.
    Hit(RecipeHandle),
    /// No recipe is available for this operation yet.
    Miss,
}
