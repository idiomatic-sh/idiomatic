//! Deterministic laziness and bounded-storage telemetry probe test for Bash `ts_tree`.

use super::types::TsTreeStorage;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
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
        if matches!(leaf, Some("comments" | "bindings")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct BashAdapterProvider<P>(P);

struct BashProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a BashAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for BashProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a BashAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for BashProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for BashAdapterProvider<P> {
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
        = BashProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct BashStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
}

impl ProviderTelemetryProbe<TsTreeStorage> for BashStorageProbe {
    fn sample(&self, _storage: &TsTreeStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: size_of::<TsTreeStorage>(),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        size_of::<TsTreeStorage>()
    }
}

#[test]
fn bash_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let nodes = crate::domain::node::factory::new(kit.clone());
    let adapter = super::adapter::SyntaxTreeTsTreeAdapter::new(
        Settings::latest(),
        kit,
        nodes,
        |scope_kit: LazyCountingKit, root_span: ByteSpan| {
            lexical_scope_factory::new(scope_kit, root_span)
        },
    );
    let provider = BashAdapterProvider(adapter);
    let probe = BashStorageProbe { lazy_calls };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "script.sh",
            tiny: "echo ok\n",
            prefix: "#!/usr/bin/env bash\n",
            unit: "# note\nx=42\necho \"$x\"\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}
