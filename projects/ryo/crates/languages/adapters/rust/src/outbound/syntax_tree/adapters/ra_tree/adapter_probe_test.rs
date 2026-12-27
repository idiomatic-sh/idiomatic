//! Deterministic laziness and bounded-storage telemetry probe test for Rust `ra_tree`.

use super::constants::REPAIRED_SOFT_CAP;
use super::types::RaTreeStorage;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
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
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "bindings" | "directives")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct RustAdapterProvider<P>(P);

struct RustProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a RustAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for RustProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a RustAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for RustProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for RustAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("source-file"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = RustProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct RustStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
}

impl ProviderTelemetryProbe<RaTreeStorage> for RustStorageProbe {
    fn sample(&self, storage: &RaTreeStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: storage.repaired.0.capacity(),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        REPAIRED_SOFT_CAP
    }
}

#[test]
fn rust_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let labels = crate::domain::labels::factory::new(kit.clone());
    let fields = crate::domain::fields::factory::new(kit.clone(), labels);
    let adapter = super::adapter::SyntaxTreeRaTreeAdapter::new(
        kit,
        fields,
        |scope_kit: LazyCountingKit, root_span: ByteSpan| {
            lexical_scope_factory::new(scope_kit, root_span)
        },
    );
    let provider = RustAdapterProvider(adapter);
    let probe = RustStorageProbe { lazy_calls };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "main.rs",
            tiny: "fn main() {}\n",
            prefix: "fn main() {\n",
            unit: "    // note\n    { let x = 42; let _y = x + 1; }\n",
            separator: "\n",
            suffix: "}\n",
        },
        &probe,
    );
}
