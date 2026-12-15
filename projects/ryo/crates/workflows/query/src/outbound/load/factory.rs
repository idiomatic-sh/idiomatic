//! Constructor-injection factory for `load` port adapters.
//!
//! The sealed relation declarations define the complete v1 numbering.
//! Catalog clones must agree for the cache lifetime. Incompatible frames or payloads
//! require distinct version labels. If a restorer changes which snapshots are valid
//! or how they are interpreted, use a distinct build identity or frame version.
//! The frame-read measurement covers validation, payload decoding and domain
//! restoration, excluding disk I/O.

use super::adapters::programs::concepts::operator_codec::service::PackRelations;
use super::adapters::programs::concepts::pack_key::service::{PackKey, PackKeyService};
use super::adapters::programs::concepts::{
    call_args_codec::service::CallArgsCodecService,
    call_codec::service::CallCodecService,
    frame_codec::service::{FrameCodec, FrameCodecService},
    operator_codec::service::OperatorCodecService,
    pack_wire::service::PackWireService,
    prefix_codec::service::PrefixCodecService,
    prefix_pattern_codec::service::PrefixPatternCodecService,
    prepared_codec::service::PreparedCodecService,
    program_codec::service::{ProgramCodec, ProgramCodecService},
    step_codec::service::StepCodecService,
};
use super::adapters::programs::types::{CodecPrimitives, PackCacheState};
use super::interface::LoadOutboundPort;
use super::types::PackCachePolicy;
use instrumentation::Instruments;
#[cfg(test)]
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_programs::load::interface::LoadServicePort;

use ryo_relations::catalog::interface::Catalog;

/// Wraps a `ryo_programs::load::interface::LoadServicePort` service as the `load` port without on-disk pack caching.
#[must_use = "use the constructed programs load adapter as a LoadOutboundPort"]
pub fn programs<L, I>(loader: L, kit: I) -> impl LoadOutboundPort
where
    L: LoadServicePort + 'static,
    I: Instruments,
{
    super::adapters::programs::factory::new(loader, (), kit)
}

/// Wraps a `ryo_programs::load::interface::LoadServicePort` service with canonical BLAKE3 keys and a fail-closed on-disk `.ryopack` cache.
#[must_use = "use the constructed cached programs load adapter as a LoadOutboundPort"]
pub fn programs_with_blake3_cache<L, C, X, I>(
    loader: L,
    catalog: C,
    snapshots: X,
    cache: PackCachePolicy,
    kit: I,
) -> impl LoadOutboundPort
where
    L: LoadServicePort + 'static,
    C: Catalog + Clone + Send + Sync,
    X: ryo_programs::ProgramSnapshots<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    let cache = PackFormat::new(catalog, kit.clone()).cache(snapshots, cache);
    super::adapters::programs::factory::new(loader, cache, kit)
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
    pub(super) fn cache<X>(
        self,
        snapshots: X,
        cache: PackCachePolicy,
    ) -> Option<PackCacheState<impl PackKey<Instruments = I>, impl FrameCodec<Instruments = I>>>
    where
        X: ryo_programs::ProgramSnapshots<Instruments = I> + Clone + Send + Sync,
    {
        let kit = self.kit.clone();
        PackCacheState::resolve(
            cache,
            PackKeyService::new(
                self.catalog.clone(),
                ryo_relations::CatalogService,
                kit.clone(),
            ),
            FrameCodecService::new(
                super::adapters::programs::types::PostcardEnvelope,
                self.codec_with(snapshots.clone()),
                move |snapshot| snapshots.restore_programs(snapshot),
                kit,
            ),
        )
    }

    #[cfg(test)]
    /// Build the graph for the selected binary payload format.
    pub(super) fn program_codec(self) -> impl ProgramCodec<Instruments = I> {
        let kit = self.kit.clone();
        self.codec_with(ryo_programs::ProgramSnapshotService::new(
            ryo_operators::factory::new(kit.clone(), {
                use ryo_table::table::interface::TableServicePort as _;
                use ryo_tree::trees::interface::TreesServicePort as _;
                let tables = ryo_table::factory::new(
                    instrumentation::Off,
                    ryo_table::row_lookup::types::IndexSpare::default(),
                );
                ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                    .lookup()
                    .clone()
            })
            .snapshots(),
            ryo_symbols::factory::new(kit.clone()),
            kit,
        ))
    }
    /// Use the same plan format as the frame restorer.
    fn codec_with<X>(self, snapshots: X) -> impl ProgramCodec<Instruments = I>
    where
        X: ryo_programs::ProgramSnapshots<Instruments = I> + Send + Sync,
    {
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
        ProgramCodecService::new(wire, operators, calls, plans, snapshots, kit)
    }
}
