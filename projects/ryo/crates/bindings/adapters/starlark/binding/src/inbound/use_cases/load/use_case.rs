//! Measured `load` use case implementing `LoadUseCase` and external `BindingServicePort`.

use super::errors::LoadError;
use super::interface::LoadUseCase;
use super::types::{PackReport, PackRequest};
use crate::application::eval::interface::EvalServicePort;
use instrumentation::{Instruments, PointName};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort;
use ryo_bindings::binding::types::{LoadedRules, Request};
use crate::domain::validation::interface::ValidationServicePort;

/// Static collaborator environment for [`LoadUseCaseImpl`].
pub(super) trait LoadEnv: Send + Sync {
    /// Request validation collaborator.
    type Validator: ValidationServicePort;
    /// Scheduled VM evaluation collaborator.
    type Eval: EvalServicePort;
    /// Measurement recorder.
    type Instruments: Instruments;
}

/// Measured use case validating requests and delegating Starlark evaluation to `EvalServicePort`.
#[derive(Debug)]
pub(super) struct LoadUseCaseImpl<E: LoadEnv> {
    /// Deterministic request validator.
    validator: E::Validator,
    /// Application-layer evaluation service.
    eval: E::Eval,
    /// Measurement kit bound at construction.
    instruments: E::Instruments,
}

impl<E: LoadEnv> LoadUseCaseImpl<E> {
    /// Bind injected collaborators once at construction.
    pub(super) const fn new(
        validator: E::Validator,
        eval: E::Eval,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            validator,
            eval,
            instruments,
        }
    }

    /// Execute measured validation and Starlark pack evaluation for `request`.
    fn run_load(&self, request: Request) -> Result<LoadedRules, BindingError> {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LoadUseCaseImpl.load)
            )),
            || {
                self.validator.validate(&request)?;
                self.eval.eval(request)
            },
        )
    }
}

impl<E: LoadEnv> LoadUseCase for LoadUseCaseImpl<E> {
    fn load(&self, request: PackRequest) -> Result<PackReport, LoadError> {
        let loaded = self.run_load(request.request)?;
        Ok(PackReport { rules: loaded.0 })
    }
}

impl<E: LoadEnv> BindingServicePort for LoadUseCaseImpl<E> {
    fn load(&self, request: Request) -> Result<LoadedRules, BindingError> {
        self.run_load(request)
    }
}
