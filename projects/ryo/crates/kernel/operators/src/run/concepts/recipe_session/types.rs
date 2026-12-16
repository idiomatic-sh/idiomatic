//! A prepared step remains valid when the worker replaces its cache entry.
use crate::kernels::types::PreparedStep;
use std::sync::Arc;

/// A share of one immutable prepared operation.
#[derive(Clone, Debug)]
pub struct RecipeHandle(pub(in crate::run::concepts) Arc<PreparedStep>);

/// A miss asks the driver to prepare the operation with this worker's inputs.
#[derive(Debug)]
pub enum RecipeLookup {
    /// The recipe already belongs to the graph or this worker.
    Hit(RecipeHandle),
    /// No recipe is available for this operation yet.
    Miss,
}
