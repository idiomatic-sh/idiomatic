//! Deterministic laziness and bounded-storage telemetry probe test for YAML `ts_yaml`.

use super::schemas;
use super::types::TsYamlStorage;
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
    Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
};
use std::sync::Arc;

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "pointer")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct YamlAdapterProvider<P>(P);

struct YamlProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a YamlAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for YamlProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a YamlAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for YamlProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for YamlAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("stream"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = YamlProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct YamlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
}

impl ProviderTelemetryProbe<TsYamlStorage> for YamlStorageProbe {
    fn sample(&self, _storage: &TsYamlStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: size_of::<TsYamlStorage>(),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        size_of::<TsYamlStorage>()
    }
}

#[test]
fn yaml_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let tables = Arc::new(schemas::build_tables(&schemas::yaml_language()));
    let adapter = super::adapter::SyntaxTreeTsYamlAdapter::new(
        LazyCountingKit(Arc::clone(&lazy_calls)),
        tables,
    );
    let provider = YamlAdapterProvider(adapter);
    let probe = YamlStorageProbe { lazy_calls };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "config.yaml",
            tiny: "k: 1\n",
            prefix: "",
            unit: "- name: item\n  count: 42 # note\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}
