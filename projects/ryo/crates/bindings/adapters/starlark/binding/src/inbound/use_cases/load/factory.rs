//! Crate-visible factory constructing `LoadUseCaseImpl` behind `LoadUseCase` + `BindingServicePort`.

use super::interface::LoadUseCase;
use super::use_case::{LoadEnv, LoadUseCaseImpl};
use crate::application::eval::interface::EvalServicePort;
use instrumentation::Instruments;
use ryo_bindings::binding::interface::BindingServicePort;
use crate::domain::validation::interface::ValidationServicePort;
use std::marker::PhantomData;

/// Collaborator pair bundling request validator and eval service under two type parameters.
trait LoadDeps: Send + Sync {
    /// Request validation collaborator.
    type Validator: ValidationServicePort;
    /// Scheduled VM evaluation collaborator.
    type Eval: EvalServicePort;
}

/// Static collaborator pair witness.
struct WiredLoadDeps<V, E>(PhantomData<fn(V, E)>);

impl<V, E> LoadDeps for WiredLoadDeps<V, E>
where
    V: ValidationServicePort,
    E: EvalServicePort,
{
    type Validator = V;
    type Eval = E;
}

/// Static environment binding collaborator deps and instrumentation under two type parameters.
struct WiredLoadEnv<D, I>(PhantomData<fn(D, I)>);

impl<D, I> LoadEnv for WiredLoadEnv<D, I>
where
    D: LoadDeps,
    I: Instruments + Send + Sync,
{
    type Validator = D::Validator;
    type Eval = D::Eval;
    type Instruments = I;
}

/// Construct a [`LoadUseCase`] (and [`BindingServicePort`]) from injected validator, eval service, and instruments.
pub(crate) fn new<V, E, I>(
    validator: V,
    eval: E,
    instruments: I,
) -> impl LoadUseCase + BindingServicePort
where
    V: ValidationServicePort,
    E: EvalServicePort,
    I: Instruments + Send + Sync,
{
    LoadUseCaseImpl::<WiredLoadEnv<WiredLoadDeps<V, E>, I>>::new(validator, eval, instruments)
}
