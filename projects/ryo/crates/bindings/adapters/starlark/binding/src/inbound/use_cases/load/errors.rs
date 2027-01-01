//! Inbound failure vocabulary for the `load` use case.

use ryo_bindings::binding::errors::BindingError;

/// Failure returned by [`super::interface::LoadUseCase::load`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    /// Request validation or Starlark evaluation failed.
    #[error(transparent)]
    Binding(#[from] BindingError),
}
