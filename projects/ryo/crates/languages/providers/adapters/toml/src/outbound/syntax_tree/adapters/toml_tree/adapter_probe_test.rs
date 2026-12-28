//! Deterministic laziness and bounded-storage telemetry probe test for TOML `toml_tree`.

use super::constants::{ARENA_RETAIN_NODES, ARENA_RETAIN_TEXT_BYTES};
use super::types::{AstNode, TomlNodeId, TomlTreeStorage};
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
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "paths")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct TomlAdapterProvider<P>(P);

struct TomlProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a TomlAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for TomlProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a TomlAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for TomlProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for TomlAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("document"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TomlProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct TomlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<TomlTreeStorage> for TomlStorageProbe {
    fn sample(&self, storage: &TomlTreeStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .arena
            .nodes
            .capacity()
            .saturating_mul(size_of::<AstNode>())
            .saturating_add(storage.arena.decoded_text.capacity())
            .saturating_add(
                storage
                    .errors
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            )
            .saturating_add(storage.decode_buf.capacity())
            .saturating_add(
                storage
                    .open_stack
                    .capacity()
                    .saturating_mul(size_of::<TomlNodeId>()),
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
fn toml_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter =
        super::adapter::SyntaxTreeTomlTreeAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
    let provider = TomlAdapterProvider(adapter);
    let cap_bytes = ARENA_RETAIN_NODES
        .saturating_mul(size_of::<AstNode>())
        .saturating_add(ARENA_RETAIN_TEXT_BYTES)
        .saturating_add(64_usize.saturating_mul(size_of::<ByteSpan>()))
        .saturating_add(1_024_usize)
        .saturating_add(64_usize.saturating_mul(size_of::<TomlNodeId>()));
    let probe = TomlStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "config.toml",
            tiny: "k = 1\n",
            prefix: "",
            unit: "# note\n[[items]]\nname = \"item\"\ncount = 42\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}
