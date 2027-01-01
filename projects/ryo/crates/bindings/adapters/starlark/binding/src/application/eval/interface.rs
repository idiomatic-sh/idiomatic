//! Application service contract orchestrating scheduled Starlark rule evaluation.

use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{LoadedRules, Request};

/// Application contract coordinating LPT batch planning and VM execution.
pub(crate) trait EvalServicePort: Send + Sync {
    /// Evaluate a validated [`Request`] into ordered typed [`LoadedRules`] definitions.
    ///
    /// # Errors
    /// Returns [`BindingError`] on import faults, evaluation errors, or invalid exports.
    fn eval(&self, request: Request) -> Result<LoadedRules, BindingError>;
}
