//! Deterministic laziness and bounded-storage telemetry probe test for `jsonc_tree`.

use super::constants::{RETAIN_ERROR_CAP, RETAIN_NODE_CAP};
use super::types::{FlatJsonNode, JsonTreeStorage};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::contract::{
    ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
    check_provider_invariants_with_probe,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{
    ByteSpan, Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
};
use std::sync::Arc;

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        if name.ends_with(".comments") {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct JsonAdapterProvider<P>(P);

struct JsonProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a JsonAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for JsonProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a JsonAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for JsonProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for JsonAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("json-text"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = JsonProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct JsonStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<JsonTreeStorage> for JsonStorageProbe {
    fn sample(&self, storage: &JsonTreeStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .nodes
            .capacity()
            .saturating_mul(size_of::<FlatJsonNode>())
            .saturating_add(
                storage
                    .errors
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            );
        StorageTelemetry {
            retained_bytes,
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

#[test]
fn json_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter =
        super::adapter::SyntaxTreeJsoncTreeAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
    let provider = JsonAdapterProvider(adapter);
    let cap_bytes = RETAIN_NODE_CAP
        .saturating_mul(size_of::<FlatJsonNode>())
        .saturating_add(RETAIN_ERROR_CAP.saturating_mul(size_of::<ByteSpan>()));
    let probe = JsonStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "data.json",
            tiny: "{}\n",
            prefix: "[\n",
            unit: "  {\"key\": \"val\", \"num\": 42}",
            separator: ",\n",
            suffix: "\n]\n",
        },
        &probe,
    );
}
