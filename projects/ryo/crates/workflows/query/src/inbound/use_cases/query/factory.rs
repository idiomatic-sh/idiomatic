//! Crate-visible factory constructing `QueryUseCaseImpl` behind `QueryUseCase`.

use super::interface::{FileLoaderServicePort, QuerySinkServicePort, QueryUseCase};
use super::types::ScreeningPolicy;
use super::use_case::{QueryEnv, QueryUseCaseImpl};
use crate::application::batch::interface::BatchServicePort;
use crate::application::compile::interface::CompileServicePort;
use instrumentation::Instruments;
use std::marker::PhantomData;

/// Static environment binding the injected compile, batch, streaming handles, and instrumentation.
struct WiredQueryEnv<C, B, L, K, I>(PhantomData<fn(C, B, L, K, I)>);

impl<C, B, L, K, I> QueryEnv for WiredQueryEnv<C, B, L, K, I>
where
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    L: FileLoaderServicePort,
    K: QuerySinkServicePort,
    I: Instruments + Send + Sync,
{
    type Compile = C;
    type Batch = B;
    type Loader = L;
    type Sink = K;
    type Instruments = I;
}

/// Construct a [`QueryUseCase`] from injected compile, batch, and instrumentation services.
pub(crate) fn new<C, B, L, K, I>(
    compile: C,
    batch: B,
    screening: ScreeningPolicy,
    instruments: I,
) -> impl QueryUseCase<Loader = L, Sink = K>
where
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    L: FileLoaderServicePort,
    K: QuerySinkServicePort,
    I: Instruments + Send + Sync,
{
    QueryUseCaseImpl::<WiredQueryEnv<C, B, L, K, I>>::new(compile, batch, screening, instruments)
}
