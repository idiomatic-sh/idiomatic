//! Deterministic laziness and bounded-storage telemetry probe test for `cssparser_tree`.

use super::constants::{
    SOFT_CAP_EXPR_DELIMS, SOFT_CAP_EXPR_KEY_BYTES, SOFT_CAP_EXPR_KEY_SLOTS, SOFT_CAP_NODES,
    SOFT_CAP_TEXT_BYTES,
};
use super::types::{CloseDelim, CssNodeRecord, CssStorage, ExprKeyScratch, OpenFrame};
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
        if matches!(leaf, Some("comments" | "tokens")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct CssAdapterProvider<P>(P);

struct CssProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a CssAdapterProvider<P>, &'a mut C, &'a mut P::Storage)> for CssProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a CssAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for CssProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for CssAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("stylesheet"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CssProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct CssStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<CssStorage> for CssStorageProbe {
    fn sample(&self, storage: &CssStorage) -> StorageTelemetry {
        let mut retained_bytes = storage
            .nodes
            .capacity()
            .saturating_mul(size_of::<CssNodeRecord>())
            .saturating_add(storage.decoded_text.0.capacity())
            .saturating_add(
                storage
                    .open_stack
                    .capacity()
                    .saturating_mul(size_of::<OpenFrame>()),
            )
            .saturating_add(
                storage
                    .diagnostics
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            )
            .saturating_add(
                storage
                    .expr_key_pool
                    .capacity()
                    .saturating_mul(size_of::<ExprKeyScratch>()),
            );
        for scratch in &storage.expr_key_pool {
            retained_bytes = retained_bytes
                .saturating_add(scratch.buf.capacity())
                .saturating_add(
                    scratch
                        .delims
                        .capacity()
                        .saturating_mul(size_of::<CloseDelim>()),
                );
        }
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
fn css_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = super::adapter::SyntaxTreeCssparserTreeAdapter::new(LazyCountingKit(Arc::clone(
        &lazy_calls,
    )));
    let provider = CssAdapterProvider(adapter);
    let cap_bytes = SOFT_CAP_NODES
        .saturating_mul(size_of::<CssNodeRecord>())
        .saturating_add(SOFT_CAP_TEXT_BYTES)
        .saturating_add(64_usize.saturating_mul(size_of::<OpenFrame>()))
        .saturating_add(64_usize.saturating_mul(size_of::<ByteSpan>()))
        .saturating_add(SOFT_CAP_EXPR_KEY_SLOTS.saturating_mul(size_of::<ExprKeyScratch>()))
        .saturating_add(SOFT_CAP_EXPR_KEY_SLOTS.saturating_mul(SOFT_CAP_EXPR_KEY_BYTES))
        .saturating_add(
            SOFT_CAP_EXPR_KEY_SLOTS
                .saturating_mul(SOFT_CAP_EXPR_DELIMS)
                .saturating_mul(size_of::<CloseDelim>()),
        );
    let probe = CssStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "style.css",
            tiny: "a { color: red; }\n",
            prefix: "",
            unit: "/* note */\n.box { margin: 10px; color: rgb(1, 2, 3); }\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}
