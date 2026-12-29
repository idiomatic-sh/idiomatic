//! Deterministic laziness and bounded-storage telemetry probe test for HTML `html5gum_tree`.

use super::constants::{RETAIN_DIAG_CAP, RETAIN_NODE_CAP, RETAIN_SLAB_BYTES, RETAIN_TOKEN_CAP};
use super::types::{ArenaNode, HtmlTreeStorage};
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
        if matches!(leaf, Some("comments" | "bindings")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct HtmlAdapterProvider<P>(P);

struct HtmlProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a HtmlAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for HtmlProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a HtmlAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for HtmlProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for HtmlAdapterProvider<P> {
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
        = HtmlProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct HtmlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<HtmlTreeStorage> for HtmlStorageProbe {
    fn sample(&self, storage: &HtmlTreeStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .arena
            .nodes
            .capacity()
            .saturating_mul(size_of::<ArenaNode>())
            .saturating_add(storage.arena.slab.capacity())
            .saturating_add(
                storage
                    .arena
                    .diagnostics
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            )
            .saturating_add(
                storage
                    .arena
                    .tokens
                    .spans
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            )
            .saturating_add(storage.arena.tokens.meta.capacity());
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
fn html_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = super::adapter::SyntaxTreeHtml5GumTreeAdapter::new(LazyCountingKit(Arc::clone(
        &lazy_calls,
    )));
    let provider = HtmlAdapterProvider(adapter);
    let cap_bytes = RETAIN_NODE_CAP
        .saturating_mul(size_of::<ArenaNode>())
        .saturating_add(RETAIN_SLAB_BYTES)
        .saturating_add(RETAIN_DIAG_CAP.saturating_mul(size_of::<ByteSpan>()))
        .saturating_add(RETAIN_TOKEN_CAP.saturating_mul(size_of::<ByteSpan>()))
        .saturating_add(RETAIN_TOKEN_CAP);
    let probe = HtmlStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "index.html",
            tiny: "<p>ok</p>\n",
            prefix: "<!doctype html><html><body>\n",
            unit: "<!-- note --><div class=\"box\"><span>text</span></div>\n",
            separator: "\n",
            suffix: "</body></html>\n",
        },
        &probe,
    );
}
