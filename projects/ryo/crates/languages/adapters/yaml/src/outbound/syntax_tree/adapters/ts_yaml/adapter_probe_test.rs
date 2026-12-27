//! Deterministic laziness and bounded-storage telemetry probe test for YAML `ts_yaml`.

use super::constants::{
    ALLOCATOR_RETAIN_BYTES, COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, RETAIN_BLOCK_SCALAR_CAP,
    RETAIN_NODE_CAP,
};
use super::types::{AllocatorSlot, BlockScalarInfo, CommentSpan, FlatYamlNode, TsYamlStorage};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::contract::{
    ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
    check_provider_invariants_with_probe,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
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

/// Measure actual heap capacity retained by every buffer and bump arena in `TsYamlStorage`.
fn retained_storage_bytes(storage: &TsYamlStorage) -> usize {
    let allocator_bytes = match &storage.allocator {
        AllocatorSlot::Uninitialized => 0_usize,
        AllocatorSlot::Ready(alloc) => alloc.capacity(),
    };
    allocator_bytes
        .saturating_add(
            storage
                .flat
                .nodes
                .capacity()
                .saturating_mul(size_of::<FlatYamlNode>()),
        )
        .saturating_add(
            storage
                .flat
                .block_scalars
                .capacity()
                .saturating_mul(size_of::<BlockScalarInfo>()),
        )
        .saturating_add(
            storage
                .flat
                .comment_spans
                .capacity()
                .saturating_mul(size_of::<CommentSpan>()),
        )
        .saturating_add(
            storage
                .comments
                .capacity()
                .saturating_mul(size_of::<RawComment>()),
        )
        .saturating_add(
            storage
                .diagnostics
                .capacity()
                .saturating_mul(size_of::<ByteSpan>()),
        )
}

/// Upper bound on retained `TsYamlStorage` bytes derived directly from adapter retain caps.
const fn storage_cap_bytes() -> usize {
    ALLOCATOR_RETAIN_BYTES
        .saturating_add(RETAIN_NODE_CAP.saturating_mul(size_of::<FlatYamlNode>()))
        .saturating_add(RETAIN_BLOCK_SCALAR_CAP.saturating_mul(size_of::<BlockScalarInfo>()))
        .saturating_add(COMMENTS_RETAIN_CAP.saturating_mul(size_of::<CommentSpan>()))
        .saturating_add(COMMENTS_RETAIN_CAP.saturating_mul(size_of::<RawComment>()))
        .saturating_add(DIAGNOSTICS_RETAIN_CAP.saturating_mul(size_of::<ByteSpan>()))
}

struct YamlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<TsYamlStorage> for YamlStorageProbe {
    fn sample(&self, storage: &TsYamlStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: retained_storage_bytes(storage),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

struct CommentQueryConsumer {
    count: usize,
}

struct CommentQueryWalk<'a, T>(&'a mut CommentQueryConsumer, &'a T);

impl<'a, T> From<(&'a mut CommentQueryConsumer, &'a T)> for CommentQueryWalk<'a, T> {
    fn from((consumer, tree): (&'a mut CommentQueryConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for CommentQueryConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CommentQueryWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CommentQueryWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.count = self.1.comments().len();
        Ok(())
    }
}

#[test]
fn yaml_adapter_satisfies_probed_laziness_and_bounded_storage() {
    assert_eq!(
        size_of::<FlatYamlNode>(),
        16_usize,
        "FlatYamlNode must stay compact at 16 bytes"
    );
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter =
        super::adapter::SyntaxTreeTsYamlAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
    let provider = YamlAdapterProvider(adapter);
    let cap_bytes = storage_cap_bytes();
    let probe = YamlStorageProbe {
        lazy_calls,
        cap_bytes,
    };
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

    // Fresh storage starts at zero retained bytes (allocator uninitialized, buffers empty).
    let mut storage = provider.storage();
    assert_eq!(probe.sample(&storage).retained_bytes, 0_usize);
    assert!(matches!(storage.allocator, AllocatorSlot::Uninitialized));

    // Walking a file with > COMMENTS_RETAIN_CAP comments grows buffers during the walk and shrinks
    // them back to <= COMMENTS_RETAIN_CAP upon completion while retaining the reusable allocator.
    let many_comments = "- item: 1 # comment\n".repeat(COMMENTS_RETAIN_CAP.saturating_mul(2_usize));
    let mut consumer = CommentQueryConsumer { count: 0_usize };
    let status = YamlProbeSession::from((&provider, &mut consumer, &mut storage)).open_tree(
        NameText::from("many.yaml"),
        ByteSlice::from(many_comments.as_bytes()),
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert!(consumer.count > COMMENTS_RETAIN_CAP);
    assert!(matches!(storage.allocator, AllocatorSlot::Ready(_)));
    let after_many = probe.sample(&storage).retained_bytes;
    assert!(after_many > 0_usize && after_many <= cap_bytes);
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);
    assert!(storage.flat.comment_spans.capacity() <= COMMENTS_RETAIN_CAP);

    // Parsing an oversized file whose arena exceeds ALLOCATOR_RETAIN_BYTES drops the bump arena.
    let unit = "- item: 1 # oversized line\n";
    let reps = ALLOCATOR_RETAIN_BYTES / unit.len() + 2_usize;
    let huge = unit.repeat(reps);
    let mut huge_consumer = CommentQueryConsumer { count: 0_usize };
    let huge_status = YamlProbeSession::from((&provider, &mut huge_consumer, &mut storage))
        .open_tree(
            NameText::from("huge.yaml"),
            ByteSlice::from(huge.as_bytes()),
        );
    assert_eq!(huge_status, Ok(SyntaxAcceptance::Accepted));
    assert!(matches!(storage.allocator, AllocatorSlot::Uninitialized));
    assert!(storage.flat.nodes.capacity() <= RETAIN_NODE_CAP);
    assert!(probe.sample(&storage).retained_bytes <= cap_bytes);
}
