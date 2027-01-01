//! Crate-visible factory constructing `CompileService` behind `CompileServicePort`.

use super::interface::CompileServicePort;
use super::service::{CompileEnv, CompileService};
use super::types::{BuiltinFilesSchemaNames, ProviderCompileMeta};
use instrumentation::Instruments;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort;
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use std::marker::PhantomData;

/// Static environment binding the injected builder, compiler, and instrumentation ports.
struct WiredCompileEnv<QB, DC, CM, I>(PhantomData<fn(QB, DC, CM, I)>);

impl<QB, DC, CM, I> CompileEnv for WiredCompileEnv<QB, DC, CM, I>
where
    QB: QueryBuilderServicePort + Send + Sync,
    DC: CompilerServicePort + Send + Sync,
    CM: CompareServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    type Query = QB;
    type Compiler = DC;
    type Compare = CM;
    type Instruments = I;
}

/// Construct a [`CompileServicePort`] bound to registered languages, built-in `files` schema, compilers, and instrumentation.
pub(crate) fn new<QB, DC, CM, I>(
    languages: Vec<ProviderCompileMeta>,
    builtin_files: BuiltinFilesSchemaNames,
    query_builder: QB,
    compiler: DC,
    compare: CM,
    instruments: I,
) -> impl CompileServicePort
where
    QB: QueryBuilderServicePort + Send + Sync,
    DC: CompilerServicePort + Send + Sync,
    CM: CompareServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    CompileService::<WiredCompileEnv<QB, DC, CM, I>>::new(
        languages,
        builtin_files,
        query_builder,
        compiler,
        compare,
        instruments,
    )
}
