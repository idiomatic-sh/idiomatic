//! Deterministic laziness and bounded-storage telemetry probe test for Markdown `pulldown_tree`.

use super::constants::{SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES};
use super::types::{MdNodeRecord, MdStorage, OpenFrame, PendingLinkDef, VerbatimSpan};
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
        if matches!(leaf, Some("comments" | "tokens")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct MarkdownAdapterProvider<P>(P);

struct MarkdownProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a MarkdownAdapterProvider<P>,
        &'a mut C,
        &'a mut P::Storage,
    )> for MarkdownProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (
            &'a MarkdownAdapterProvider<P>,
            &'a mut C,
            &'a mut P::Storage,
        ),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for MarkdownProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for MarkdownAdapterProvider<P> {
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
        = MarkdownProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct MarkdownStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<MdStorage> for MarkdownStorageProbe {
    fn sample(&self, storage: &MdStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .nodes
            .capacity()
            .saturating_mul(size_of::<MdNodeRecord>())
            .saturating_add(storage.text_buf.0.capacity())
            .saturating_add(
                storage
                    .open_stack
                    .capacity()
                    .saturating_mul(size_of::<OpenFrame>()),
            )
            .saturating_add(
                storage
                    .verbatim_spans
                    .capacity()
                    .saturating_mul(size_of::<VerbatimSpan>()),
            )
            .saturating_add(
                storage
                    .link_ref_counts
                    .capacity()
                    .saturating_mul(size_of::<(String, i64)>()),
            )
            .saturating_add(
                storage
                    .footnote_ref_counts
                    .capacity()
                    .saturating_mul(size_of::<(String, i64)>()),
            )
            .saturating_add(
                storage
                    .link_defs
                    .capacity()
                    .saturating_mul(size_of::<PendingLinkDef>()),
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
fn markdown_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = super::adapter::SyntaxTreePulldownTreeAdapter::new(LazyCountingKit(Arc::clone(
        &lazy_calls,
    )));
    let provider = MarkdownAdapterProvider(adapter);
    let cap_bytes = SOFT_CAP_NODES
        .saturating_mul(size_of::<MdNodeRecord>())
        .saturating_add(SOFT_CAP_TEXT_BYTES)
        .saturating_add(64_usize.saturating_mul(size_of::<OpenFrame>()))
        .saturating_add(64_usize.saturating_mul(size_of::<VerbatimSpan>()))
        .saturating_add(128_usize.saturating_mul(size_of::<(String, i64)>()))
        .saturating_add(64_usize.saturating_mul(size_of::<(String, i64)>()))
        .saturating_add(64_usize.saturating_mul(size_of::<PendingLinkDef>()));
    let probe = MarkdownStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "doc.md",
            tiny: "# Hi\n",
            prefix: "",
            unit: "<!-- note -->\n## Section\n\nParagraph with `code` and [link](https://example.com).\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}
