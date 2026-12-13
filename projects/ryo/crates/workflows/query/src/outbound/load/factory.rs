//! Constructor-injection factory for `load` port adapters.

use super::adapters::programs::adapter::LoadProgramsAdapter;
use super::adapters::programs::concepts::pack_key::service::PackKeyService;
use super::adapters::programs::concepts::{
    call_args_codec::service::CallArgsCodecService,
    call_codec::service::CallCodecService,
    operator_codec::service::OperatorCodecService,
    pack_wire::service::PackWireService,
    prefix_codec::service::PrefixCodecService,
    prefix_pattern_codec::service::PrefixPatternCodecService,
    prepared_codec::service::PreparedCodecService,
    program_codec::service::{ProgramCodec, ProgramCodecService},
    step_codec::service::StepCodecService,
};
use super::interface::LoadPort;
use super::types::PackCachePolicy;
use instrumentation::Instruments;
use ryo_programs::Load;
use ryo_relations::Catalog;

/// Wraps a `ryo_programs::Load` service as the `load` port without on-disk pack caching.
#[must_use = "use the constructed programs load adapter as a LoadPort"]
pub fn programs<L, I>(loader: L, kit: I) -> impl LoadPort
where
    L: Load + 'static,
    I: Instruments,
{
    LoadProgramsAdapter::new(loader, kit)
}

/// Wraps a `ryo_programs::Load` service with canonical BLAKE3 keys and a fail-closed on-disk `.ryopack` cache.
#[must_use = "use the constructed cached programs load adapter as a LoadPort"]
pub fn programs_with_blake3_cache<L, C, I>(
    loader: L,
    catalog: C,
    cache: PackCachePolicy,
    kit: I,
) -> impl LoadPort
where
    L: Load + 'static,
    C: Catalog + Clone + Send + Sync,
    I: Instruments,
{
    LoadProgramsAdapter::with_cache(
        loader,
        cache,
        PackKeyService::new(catalog.clone(), kit.clone()),
        program_codec(catalog, kit.clone()),
        kit,
    )
}

/// Bind both directions of the pack format to the same catalog and load recorder.
pub(super) fn program_codec<C, I>(catalog: C, kit: I) -> impl ProgramCodec<Instruments = I>
where
    C: Catalog + Clone + Send + Sync,
    I: Instruments,
{
    let wire = PackWireService::new(kit.clone());
    let operators = OperatorCodecService::new(wire.clone(), catalog, kit.clone());
    let arguments = CallArgsCodecService::new(wire.clone(), operators.clone(), kit.clone());
    let calls = CallCodecService::new(wire.clone(), operators.clone(), arguments, kit.clone());
    let steps = StepCodecService::new(wire.clone(), operators.clone(), kit.clone());
    let patterns = PrefixPatternCodecService::new(wire.clone(), operators.clone(), kit.clone());
    let prefixes = PrefixCodecService::new(wire.clone(), operators.clone(), patterns, kit.clone());
    let plans = PreparedCodecService::new(
        wire.clone(),
        operators.clone(),
        calls.clone(),
        steps,
        prefixes,
        kit.clone(),
    );
    ProgramCodecService::new(
        wire,
        operators,
        calls,
        plans,
        ryo_programs::ProgramSnapshots::new(kit.clone()),
        kit,
    )
}
