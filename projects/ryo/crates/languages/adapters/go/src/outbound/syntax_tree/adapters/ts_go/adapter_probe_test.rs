//! Deterministic laziness and bounded-storage telemetry probe test for pure-Rust flat Go adapter.

use super::constants::{
    BINDING_EXTRA_DECLS_RETAIN_CAP, BINDING_OCCURRENCES_RETAIN_CAP, BINDING_SCOPES_RETAIN_CAP,
    BINDING_STACK_RETAIN_CAP, BINDING_SYMBOLS_RETAIN_CAP, COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP,
    NODES_RETAIN_CAP, TOKENS_RETAIN_CAP,
};
use super::types::{DraftNode, FlatGoNode, GoOccurrence, GoSymbol, LexToken, TsGoStorage};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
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
        if matches!(leaf, Some("comments" | "bindings" | "qualified")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct GoAdapterProvider<P>(P);

struct GoProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a GoAdapterProvider<P>, &'a mut C, &'a mut P::Storage)> for GoProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a GoAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for GoProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for GoAdapterProvider<P> {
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
        = GoProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct GoStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<TsGoStorage> for GoStorageProbe {
    fn sample(&self, storage: &TsGoStorage) -> StorageTelemetry {
        let bindings = &storage.bindings;
        let retained_bytes =
            storage
                .nodes
                .capacity()
                .saturating_mul(size_of::<FlatGoNode>())
                .saturating_add(
                    storage
                        .tokens
                        .capacity()
                        .saturating_mul(size_of::<LexToken>()),
                )
                .saturating_add(
                    storage
                        .draft
                        .capacity()
                        .saturating_mul(size_of::<DraftNode>()),
                )
                .saturating_add(
                    bindings
                        .symbols
                        .capacity()
                        .saturating_mul(size_of::<GoSymbol>()),
                )
                .saturating_add(bindings.occurrences.capacity().saturating_mul(size_of::<(
                    ByteSpan,
                    GoOccurrence,
                )>(
                )))
                .saturating_add(bindings.scope_by_node.capacity().saturating_mul(size_of::<(
                    u32,
                    u32,
                )>(
                )))
                .saturating_add(bindings.extra_decls.capacity().saturating_mul(size_of::<(
                    u32,
                    ByteSpan,
                )>(
                )))
                .saturating_add(
                    bindings
                        .scope_stack
                        .capacity()
                        .saturating_mul(size_of::<u32>()),
                )
                .saturating_add(
                    bindings
                        .undo_marks
                        .capacity()
                        .saturating_mul(size_of::<usize>()),
                )
                .saturating_add(
                    storage
                        .comments
                        .capacity()
                        .saturating_mul(size_of::<RawComment>()),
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
fn go_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter =
        super::adapter::SyntaxTreeTsGoAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
    let provider = GoAdapterProvider(adapter);
    let cap_bytes = NODES_RETAIN_CAP
        .saturating_mul(size_of::<FlatGoNode>())
        .saturating_add(TOKENS_RETAIN_CAP.saturating_mul(size_of::<LexToken>()))
        .saturating_add(DRAFT_RETAIN_CAP.saturating_mul(size_of::<DraftNode>()))
        .saturating_add(BINDING_SYMBOLS_RETAIN_CAP.saturating_mul(size_of::<GoSymbol>()))
        .saturating_add(
            BINDING_OCCURRENCES_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(ByteSpan, GoOccurrence)>()),
        )
        .saturating_add(
            BINDING_SCOPES_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(u32, u32)>()),
        )
        .saturating_add(BINDING_EXTRA_DECLS_RETAIN_CAP.saturating_mul(size_of::<(u32, ByteSpan)>()))
        .saturating_add(BINDING_STACK_RETAIN_CAP.saturating_mul(size_of::<u32>()))
        .saturating_add(BINDING_STACK_RETAIN_CAP.saturating_mul(size_of::<usize>()))
        .saturating_add(COMMENTS_RETAIN_CAP.saturating_mul(size_of::<RawComment>()));
    let probe = GoStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "main.go",
            tiny: "package main\n",
            prefix: "package main\nfunc main() {\n",
            unit: "\t// note\n\t{ x := 42; _ = x }\n",
            separator: "\n",
            suffix: "}\n",
        },
        &probe,
    );
}
