//! Deterministic laziness and bounded-storage telemetry probe test for `oxc_tree`.

use super::constants::{
    ACCESS_COUNTS_RETAIN_CAP, ALLOCATOR_RETAIN_BYTES, FLOW_REGIONS_RETAIN_CAP,
    PURE_CACHE_RETAIN_CAP, REGEX_CACHE_RETAIN_CAP, TEXT_SCRATCH_RETAIN_BYTES,
    TOKEN_SCRATCH_RETAIN_CAP,
};
use super::types::{
    AccessCount, CachedPattern, ContextRange, NodeIdx, NodeKey, OxcExpressionEffect, OxcSpanBounds,
    OxcTreeStorage, TriviaEntry,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use oxc_allocator::Address;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::decoded::types::{DecodedText, FloatBits, FloatBuffer};
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::FlowRegion;
use ryo_language::walk::concepts::syntax_tree_provider::contract::{
    ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
    check_provider_invariants_with_probe,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{
    Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName, Position, PropertyId,
    SyntaxAcceptance,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct ProbeDecoder;

impl DecodedServicePort for ProbeDecoder {
    fn exact_digits(&self, _: NameText<'_>, _: FloatBits) -> Flag {
        Flag::Raised
    }

    fn binary64_text<'b>(&self, _: FloatBits, _: &'b mut FloatBuffer) -> NameText<'b> {
        NameText::from("0")
    }

    fn decoded_at<'e>(&self, _: &'e Elements, _: Position) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }

    fn property_at<'e>(&self, _: &'e Elements, _: Position, _: PropertyId) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }
}

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("semantic" | "comments" | "cfg" | "flow")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct OxcAdapterProvider<P>(P);

struct OxcProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a OxcAdapterProvider<P>, &'a mut C, &'a mut P::Storage)> for OxcProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a OxcAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for OxcProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for OxcAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("program"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = OxcProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct OxcStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

fn measure_storage_bytes(storage: &OxcTreeStorage) -> usize {
    let sc = &storage.scratch;
    storage
        .allocator
        .capacity()
        .saturating_add(sc.text_scratch.capacity())
        .saturating_add(
            sc.access_counts
                .reads
                .capacity()
                .saturating_mul(size_of::<AccessCount>()),
        )
        .saturating_add(
            sc.access_counts
                .writes
                .capacity()
                .saturating_mul(size_of::<AccessCount>()),
        )
        .saturating_add(
            sc.child_spans
                .capacity()
                .saturating_mul(size_of::<OxcSpanBounds>()),
        )
        .saturating_add(
            sc.contexts
                .capacity()
                .saturating_mul(size_of::<ContextRange>()),
        )
        .saturating_add(
            sc.trivia
                .capacity()
                .saturating_mul(size_of::<TriviaEntry>()),
        )
        .saturating_add(
            sc.pure_cache
                .capacity()
                .saturating_mul(size_of::<(Address, OxcExpressionEffect)>()),
        )
        .saturating_add(
            sc.regex_cache
                .capacity()
                .saturating_mul(size_of::<(NodeKey, CachedPattern)>()),
        )
        .saturating_add(
            sc.flow_regions
                .capacity()
                .saturating_mul(size_of::<(NodeIdx, FlowRegion)>()),
        )
}

const fn storage_cap_bytes() -> usize {
    ALLOCATOR_RETAIN_BYTES
        .saturating_add(TEXT_SCRATCH_RETAIN_BYTES)
        .saturating_add(
            ACCESS_COUNTS_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<AccessCount>()),
        )
        .saturating_add(TOKEN_SCRATCH_RETAIN_CAP.saturating_mul(size_of::<OxcSpanBounds>()))
        .saturating_add(TOKEN_SCRATCH_RETAIN_CAP.saturating_mul(size_of::<ContextRange>()))
        .saturating_add(TOKEN_SCRATCH_RETAIN_CAP.saturating_mul(size_of::<TriviaEntry>()))
        .saturating_add(
            PURE_CACHE_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(Address, OxcExpressionEffect)>()),
        )
        .saturating_add(
            REGEX_CACHE_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(NodeKey, CachedPattern)>()),
        )
        .saturating_add(
            FLOW_REGIONS_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(NodeIdx, FlowRegion)>()),
        )
}

impl ProviderTelemetryProbe<OxcTreeStorage> for OxcStorageProbe {
    fn sample(&self, storage: &OxcTreeStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: measure_storage_bytes(storage),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

#[test]
fn provider_invariants_with_probe() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = super::adapter::SyntaxTreeOxcTreeAdapter::new(
        LazyCountingKit(Arc::clone(&lazy_calls)),
        ProbeDecoder,
    );
    let provider = OxcAdapterProvider(adapter);
    let probe = OxcStorageProbe {
        lazy_calls,
        cap_bytes: storage_cap_bytes(),
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "sample.ts",
            tiny: "const a = 1;\n",
            prefix: "export const items = [\n",
            unit: "  /* note */ (() => { const x = 1; return x + 2; })()",
            separator: ",\n",
            suffix: "\n];\n",
        },
        &probe,
    );
}
