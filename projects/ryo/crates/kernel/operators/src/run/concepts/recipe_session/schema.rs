//! Convert an owned result into a reusable worker handle.
use super::types::RecipeHandle;
use crate::kernels::types::PreparedStep;
use std::sync::Arc;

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
