//! Deterministic laziness and bounded-storage telemetry probe test for Elixir `ts_tree`.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, PARSER_RETAIN_BYTES};
use super::types::{ExScopeBuilderService, ExTreeStorage, ParserSlot};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::marker::PhantomData;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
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
use tree_sitter::Parser;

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

struct ElixirAdapterProvider<P>(P);

struct ElixirProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a ElixirAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for ElixirProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (
            &'a ElixirAdapterProvider<P>,
            &'a mut C,
            &'a mut P::Storage,
        ),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for ElixirProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for ElixirAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("source"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ElixirProbeSession<'a, P, C>
    where
        Self: 'a;
}

/// Measure actual heap capacity retained by every buffer and active parser handle in `ExTreeStorage`.
fn retained_storage_bytes(storage: &ExTreeStorage) -> usize {
    let parser_bytes = match &storage.parser {
        ParserSlot::Uninitialized => 0_usize,
        ParserSlot::Ready(_) => size_of::<Parser>(),
    };
    parser_bytes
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

/// Upper bound on retained `ExTreeStorage` bytes derived directly from adapter retain caps.
const fn storage_cap_bytes() -> usize {
    size_of::<Parser>()
        .saturating_add(COMMENTS_RETAIN_CAP.saturating_mul(size_of::<RawComment>()))
        .saturating_add(DIAGNOSTICS_RETAIN_CAP.saturating_mul(size_of::<ByteSpan>()))
}

struct ElixirStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<ExTreeStorage> for ElixirStorageProbe {
    fn sample(&self, storage: &ExTreeStorage) -> StorageTelemetry {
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
fn elixir_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let nodes = crate::domain::node::factory::new(kit.clone());
    let adapter = super::adapter::SyntaxTreeTsTreeAdapter::new(
        kit,
        nodes,
        ExScopeBuilderService(
            |scope_kit: LazyCountingKit, root_span: ByteSpan| {
                lexical_scope_factory::new(scope_kit, root_span)
            },
            PhantomData,
        ),
    );
    let provider = ElixirAdapterProvider(adapter);
    let cap_bytes = storage_cap_bytes();
    let probe = ElixirStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "demo.ex",
            tiny: "defmodule A do end\n",
            prefix: "defmodule Demo do\n  def run do\n",
            unit: "    # note\n    x = 42\n",
            separator: "\n",
            suffix: "    x\n  end\nend\n",
        },
        &probe,
    );

    // Fresh storage starts at zero retained bytes (parser uninitialized, buffers empty).
    let mut storage = provider.storage();
    assert_eq!(probe.sample(&storage).retained_bytes, 0_usize);
    assert!(matches!(storage.parser, ParserSlot::Uninitialized));

    // Walking a file with > COMMENTS_RETAIN_CAP comments grows buffers during the walk and shrinks
    // them back to <= COMMENTS_RETAIN_CAP upon completion while retaining the reusable parser.
    let body = "    # comment\n    x = 1\n".repeat(COMMENTS_RETAIN_CAP.saturating_mul(2_usize));
    let many_comments = format!("defmodule Many do\n  def run do\n{body}    x\n  end\nend\n");
    let mut consumer = CommentQueryConsumer { count: 0_usize };
    let status = ElixirProbeSession::from((&provider, &mut consumer, &mut storage)).open_tree(
        NameText::from("many.ex"),
        ByteSlice::from(many_comments.as_bytes()),
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert!(consumer.count > COMMENTS_RETAIN_CAP);
    assert!(matches!(storage.parser, ParserSlot::Ready(_)));
    let after_many = probe.sample(&storage).retained_bytes;
    assert!(after_many > 0_usize && after_many <= cap_bytes);
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);

    // Parsing an oversized file (> PARSER_RETAIN_BYTES) drops the C parser to release C heap memory.
    let unit = "  # oversized line\n  def f, do: 1\n";
    let reps = PARSER_RETAIN_BYTES / unit.len() + 2_usize;
    let huge = format!("defmodule Huge do\n{}end\n", unit.repeat(reps));
    assert!(huge.len() > PARSER_RETAIN_BYTES);
    let mut huge_consumer = CommentQueryConsumer { count: 0_usize };
    let huge_status = ElixirProbeSession::from((&provider, &mut huge_consumer, &mut storage))
        .open_tree(NameText::from("huge.ex"), ByteSlice::from(huge.as_bytes()));
    assert_eq!(huge_status, Ok(SyntaxAcceptance::Accepted));
    assert!(matches!(storage.parser, ParserSlot::Uninitialized));
    assert!(probe.sample(&storage).retained_bytes <= cap_bytes);
}
