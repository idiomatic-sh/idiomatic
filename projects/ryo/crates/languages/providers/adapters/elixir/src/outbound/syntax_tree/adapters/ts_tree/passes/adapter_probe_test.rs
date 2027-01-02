//! Deterministic laziness and bounded-storage telemetry probe test for pure-Rust Elixir `ts_tree`.

use super::super::adapter::SyntaxTreeTsTreeAdapter;
use super::super::constants::COMMENTS_RETAIN_CAP;
use super::super::types::ExTreeStorage;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as provider_contract, ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
};
use ryo_parser::tree::types::BufferCapacity;
use ryo_parser_elixir::MAX_RETAINED_CAPACITY;
use std::sync::Arc;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::{
    RejectingValidatorConsumer, TestFlatTreeValidator,
};
use ryo_parser::flat_tree_validator::interface_test::RejectingFlatTreeValidator;

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "bindings" | "qualified")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX, "counter overflow");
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
    From<(
        &'a ElixirAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for ElixirProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a ElixirAdapterProvider<P>,
            TreeSessionContext<'a, C, P::Storage>,
        ),
    ) -> Self {
        Self(P::Session::from((
            &provider.0,
            TreeSessionContext {
                consumer: context.consumer,
                storage: context.storage,
            },
        )))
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
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("source"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ElixirProbeSession<'a, P, C>
    where
        Self: 'a;
}

/// Measure 100% of retained element capacity owned by `ExTreeStorage`.
fn retained_storage_bytes(storage: &ExTreeStorage) -> usize {
    usize::from(storage.parser.retained_capacity()).saturating_add(storage.comments.capacity())
}

/// Upper bound on retained `ExTreeStorage` element capacity derived directly from parser and adapter retain caps.
const fn storage_cap_bytes() -> usize {
    MAX_RETAINED_CAPACITY.saturating_add(COMMENTS_RETAIN_CAP)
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
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CommentQueryWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CommentQueryWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.count = self.1.comments().len();
        Ok(())
    }
}

fn assert_storage_within_caps(
    storage: &ExTreeStorage,
    probe: &ElixirStorageProbe,
    cap_bytes: usize,
) {
    assert!(
        probe.sample(storage).retained_bytes <= cap_bytes,
        "retained bytes after tiny file must stay bounded"
    );
    assert!(
        storage.parser.retained_capacity() <= BufferCapacity::from(MAX_RETAINED_CAPACITY),
        "parser retained element capacity must be capped"
    );
    assert!(
        storage.comments.capacity() <= COMMENTS_RETAIN_CAP,
        "comments capacity must be capped"
    );
}

fn run_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let adapter = SyntaxTreeTsTreeAdapter::new(kit);
    let provider = ElixirAdapterProvider(adapter);
    let cap_bytes = storage_cap_bytes();
    let probe = ElixirStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    provider_contract::check_provider_invariants_with_probe(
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

    let mut storage = provider.storage();
    assert_eq!(
        probe.sample(&storage).retained_bytes,
        0_usize,
        "fresh storage must hold zero retained bytes"
    );

    let body = "    # comment\n    x = 1\n".repeat(COMMENTS_RETAIN_CAP.saturating_mul(2_usize));
    let many_comments = format!("defmodule Many do\n  def run do\n{body}    x\n  end\nend\n");
    let mut consumer = CommentQueryConsumer { count: 0_usize };
    let status = ElixirProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(
        NameText::from("many.ex"),
        ByteSlice::from(many_comments.as_bytes()),
    );
    assert_eq!(
        status,
        Ok(SyntaxAcceptance::Accepted),
        "many-comment module must parse cleanly"
    );
    assert!(
        consumer.count > COMMENTS_RETAIN_CAP,
        "must observe > COMMENTS_RETAIN_CAP comments"
    );
    let after_many = probe.sample(&storage).retained_bytes;
    assert!(
        after_many > 0_usize && after_many <= cap_bytes,
        "retained storage must shrink back under cap"
    );

    let unit = "  # oversized line\n  def f, do: 1\n";
    let reps = (256_usize * 1024_usize) / unit.len() + 2_usize;
    let huge = format!("defmodule Huge do\n{}end\n", unit.repeat(reps));
    assert!(huge.len() > 256_usize * 1024_usize, "huge sample > 256 KiB");
    let mut huge_consumer = CommentQueryConsumer { count: 0_usize };
    let huge_status = ElixirProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut huge_consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(NameText::from("huge.ex"), ByteSlice::from(huge.as_bytes()));
    assert_eq!(
        huge_status,
        Ok(SyntaxAcceptance::Accepted),
        "huge module must parse cleanly"
    );
    assert!(
        huge_consumer.count > COMMENTS_RETAIN_CAP,
        "huge module must report all comments"
    );
    let after_huge = probe.sample(&storage).retained_bytes;
    assert!(
        after_huge > 0_usize && after_huge <= cap_bytes,
        "retained bytes after huge file must stay bounded"
    );

    let mut tiny_consumer = CommentQueryConsumer { count: 0_usize };
    let tiny_status = ElixirProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut tiny_consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(
        NameText::from("tiny.ex"),
        ByteSlice::from(b"defmodule A do end\n".as_slice()),
    );
    assert_eq!(
        tiny_status,
        Ok(SyntaxAcceptance::Accepted),
        "tiny module must parse cleanly"
    );
    assert_eq!(tiny_consumer.count, 0_usize, "tiny module has 0 comments");
    assert_storage_within_caps(&storage, &probe, cap_bytes);

    for mode in [
        RejectingFlatTreeValidator::RejectTree,
        RejectingFlatTreeValidator::RejectSpans,
    ] {
        let mut rejecting = RejectingValidatorConsumer {
            mode,
            walk_calls: 0_usize,
        };
        let rejected = ElixirProbeSession::from((
            &provider,
            TreeSessionContext {
                consumer: &mut rejecting,
                storage: &mut storage,
            },
        ))
        .open_tree(
            NameText::from("checked.ex"),
            ByteSlice::from(b"# comment\ndefmodule A do end\n".as_slice()),
        );
        assert_eq!(
            rejected,
            Err(WalkError::Library),
            "rejecting DIP flat-tree validator ({mode:?}) must abort with WalkError::Library"
        );
        assert_eq!(
            rejecting.walk_calls, 0_usize,
            "rejecting DIP validator ({mode:?}) must abort before walking"
        );
        assert!(
            storage.parser.tokens().is_empty() && storage.comments.is_empty(),
            "rejecting DIP validator ({mode:?}) must reset parser storage"
        );
    }
}

type Input = ();
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("elixir_adapter_satisfies_probed_laziness_and_bounded_storage"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("ok"),
}];

fn subject((): Input) -> Value {
    run_probed_laziness_and_bounded_storage();
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
