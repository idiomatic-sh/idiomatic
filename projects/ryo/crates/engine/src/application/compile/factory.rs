//! Crate-visible factory constructing `CompileService` behind `CompileServicePort`.

use super::interface::CompileServicePort;
use super::service::{CompileEnv, CompileService};
use super::types::ProviderCompileMeta;
use instrumentation::Instruments;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort;
use ryo_plan::compare_plan::interface::ComparePlanServicePort;
use ryo_plan::pattern_plan::interface::PatternPlanServicePort;
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use std::marker::PhantomData;

/// Static environment binding the injected planner, builder, compiler, and instrumentation ports.
struct WiredCompileEnv<PP, CP, QB, DC, CM, I>(PhantomData<fn(PP, CP, QB, DC, CM, I)>);

impl<PP, CP, QB, DC, CM, I> CompileEnv for WiredCompileEnv<PP, CP, QB, DC, CM, I>
where
    PP: PatternPlanServicePort + Send + Sync,
    CP: ComparePlanServicePort + Send + Sync,
    QB: QueryBuilderServicePort + Send + Sync,
    DC: CompilerServicePort + Send + Sync,
    CM: CompareServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    type PatternPlan = PP;
    type ComparePlan = CP;
    type QueryBuilder = QB;
    type Compiler = DC;
    type Compare = CM;
    type Instruments = I;
}

/// Construct a [`CompileServicePort`] bound to provider metadata, compilers, and instrumentation.
pub(crate) fn new<PP, CP, QB, DC, CM, I>(
    meta: ProviderCompileMeta,
    pattern_plan: PP,
    compare_plan: CP,
    query_builder: QB,
    compiler: DC,
    compare: CM,
    instruments: I,
) -> impl CompileServicePort
where
    PP: PatternPlanServicePort + Send + Sync,
    CP: ComparePlanServicePort + Send + Sync,
    QB: QueryBuilderServicePort + Send + Sync,
    DC: CompilerServicePort + Send + Sync,
    CM: CompareServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    CompileService::<WiredCompileEnv<PP, CP, QB, DC, CM, I>>::new(
        meta,
        pattern_plan,
        compare_plan,
        query_builder,
        compiler,
        compare,
        instruments,
    )
}
