//! Constructor-injection factory for `load` port adapters.
//!
//! The sealed relation declarations define the complete v1 numbering.
//! Catalog clones must agree for the cache lifetime. Incompatible frames or payloads
//! require distinct version labels. If a restorer changes which snapshots are valid
//! or how they are interpreted, use a distinct build identity or frame version.
//! The frame-read measurement covers validation, payload decoding and domain
//! restoration, excluding disk I/O.

use super::adapters::programs::adapter::LoadProgramsAdapter;
use super::adapters::programs::concepts::operator_codec::service::PackRelations;
use super::adapters::programs::concepts::pack_key::service::PackKeyService;
use super::adapters::programs::concepts::program_codec::service::SnapshotPrograms;
use super::adapters::programs::concepts::{
    call_args_codec::service::CallArgsCodecService,
    call_codec::service::CallCodecService,
    frame_codec::service::FrameCodecService,
    operator_codec::service::OperatorCodecService,
    pack_wire::service::PackWireService,
    prefix_codec::service::PrefixCodecService,
    prefix_pattern_codec::service::PrefixPatternCodecService,
    prepared_codec::service::PreparedCodecService,
    program_codec::service::{ProgramCodec, ProgramCodecService},
    step_codec::service::StepCodecService,
};
use super::adapters::programs::types::CodecPrimitives;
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
    PackFormat::new(catalog, kit).cached(loader, cache)
}

/// Catalog and recorder that determine the cache's binary representation.
pub(super) struct PackFormat<C, I> {
    /// Shared numbering policy.
    catalog: C,
    /// Recorder held by all child codecs.
    kit: I,
}

impl<C, I> PackFormat<C, I>
where
    C: PackRelations + Clone + Send + Sync,
    I: Instruments,
{
    /// Select one format for reading and writing.
    pub(super) const fn new(catalog: C, kit: I) -> Self {
        Self { catalog, kit }
    }

    /// Select one numbering policy for addressing and interpreting cached programs.
    pub(super) fn cached<L>(self, loader: L, cache: PackCachePolicy) -> impl LoadPort
    where
        L: Load,
    {
        let kit = self.kit.clone();
        LoadProgramsAdapter::with_cache(
            loader,
            cache,
            PackKeyService::new(
                self.catalog.clone(),
                ryo_relations::CatalogService,
                kit.clone(),
            ),
            FrameCodecService::new(
                super::adapters::programs::types::PostcardEnvelope,
                self.program_codec(),
                ryo_programs::restore_programs,
                kit.clone(),
            ),
            kit,
        )
    }

    /// Build the graph for the selected binary payload format.
    pub(super) fn program_codec(self) -> impl ProgramCodec<Instruments = I> {
        let Self { catalog, kit } = self;
        let wire = PackWireService::new(kit.clone());
        let operators = OperatorCodecService::new(wire.clone(), catalog, kit.clone());
        let primitives = CodecPrimitives {
            wire: wire.clone(),
            operators: operators.clone(),
        };
        let arguments = CallArgsCodecService::new(primitives.clone(), kit.clone());
        let calls = CallCodecService::new(wire.clone(), operators.clone(), arguments, kit.clone());
        let steps = StepCodecService::new(primitives.clone(), kit.clone());
        let patterns = PrefixPatternCodecService::new(primitives, kit.clone());
        let prefixes =
            PrefixCodecService::new(wire.clone(), operators.clone(), patterns, kit.clone());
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
}

impl<I: Instruments> SnapshotPrograms for ryo_programs::ProgramSnapshots<I> {
    type Instruments = I;
    fn snapshot_programs(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<ryo_programs::ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault> {
        ryo_programs::ProgramSnapshots::snapshot_programs(self, programs)
    }
}
