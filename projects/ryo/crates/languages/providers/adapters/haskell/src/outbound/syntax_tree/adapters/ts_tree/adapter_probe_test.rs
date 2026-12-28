//! Deterministic laziness and bounded-storage telemetry probe test for pure-Rust Haskell `ts_tree`.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP};
use super::types::TsTreeStorage;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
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
use ryo_parser_haskell::HaskellParserStorage;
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

struct HaskellAdapterProvider<P>(P);

struct HaskellProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a HaskellAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for HaskellProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (
            &'a HaskellAdapterProvider<P>,
            &'a mut C,
            &'a mut P::Storage,
        ),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for HaskellProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for HaskellAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("haskell"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = HaskellProbeSession<'a, P, C>
    where
        Self: 'a;
}

/// Measure 100% of retained heap capacity owned by `TsTreeStorage` (zero C FFI parser heap).
fn retained_storage_bytes(storage: &TsTreeStorage) -> usize {
    storage
        .parser
        .retained_bytes()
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

/// Upper bound on retained `TsTreeStorage` bytes derived directly from parser and adapter retain caps.
const fn storage_cap_bytes() -> usize {
    HaskellParserStorage::max_retained_bytes()
        .saturating_add(COMMENTS_RETAIN_CAP.saturating_mul(size_of::<RawComment>()))
        .saturating_add(DIAGNOSTICS_RETAIN_CAP.saturating_mul(size_of::<ByteSpan>()))
}

struct HaskellStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<TsTreeStorage> for HaskellStorageProbe {
    fn sample(&self, storage: &TsTreeStorage) -> StorageTelemetry {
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

struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for CommentQueryConsumer {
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

#[test]
fn haskell_adapter_satisfies_probed_laziness_and_bounded_storage() {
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
    let provider = HaskellAdapterProvider(adapter);
    let cap_bytes = storage_cap_bytes();
    let probe = HaskellStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "Main.hs",
            tiny: "module Main where\n",
            prefix: "module Main where\nmain :: IO ()\nmain = do\n",
            unit: "  -- note\n  let x = 42\n",
            separator: "\n",
            suffix: "  pure ()\n",
        },
        &probe,
    );

    let mut storage = provider.storage();
    assert_eq!(probe.sample(&storage).retained_bytes, 0_usize);

    let body = "  -- comment\n  let x = 1\n".repeat(COMMENTS_RETAIN_CAP.saturating_mul(2_usize));
    let many_comments = format!("module Many where\nmain :: IO ()\nmain = do\n{body}  pure ()\n");
    let mut consumer = CommentQueryConsumer { count: 0_usize };
    let status = HaskellProbeSession::from((&provider, &mut consumer, &mut storage)).open_tree(
        NameText::from("Many.hs"),
        ByteSlice::from(many_comments.as_bytes()),
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert!(consumer.count > COMMENTS_RETAIN_CAP);
    let after_many = probe.sample(&storage).retained_bytes;
    assert!(after_many > 0_usize && after_many <= cap_bytes);
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);

    let unit = "-- oversized line\nf :: Int\nf = 1\n";
    let reps = (256_usize * 1024_usize) / unit.len() + 2_usize;
    let huge = format!("module Huge where\n{}", unit.repeat(reps));
    assert!(huge.len() > 256_usize * 1024_usize);
    let mut huge_consumer = CommentQueryConsumer { count: 0_usize };
    let huge_status = HaskellProbeSession::from((&provider, &mut huge_consumer, &mut storage))
        .open_tree(NameText::from("Huge.hs"), ByteSlice::from(huge.as_bytes()));
    assert_eq!(huge_status, Ok(SyntaxAcceptance::Accepted));
    assert!(huge_consumer.count > COMMENTS_RETAIN_CAP);
    let after_huge = probe.sample(&storage).retained_bytes;
    assert!(after_huge > 0_usize && after_huge <= cap_bytes);

    let mut tiny_consumer = CommentQueryConsumer { count: 0_usize };
    let tiny_status = HaskellProbeSession::from((&provider, &mut tiny_consumer, &mut storage))
        .open_tree(
            NameText::from("Tiny.hs"),
            ByteSlice::from(b"module Main where\n".as_slice()),
        );
    assert_eq!(tiny_status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(tiny_consumer.count, 0_usize);
    assert!(probe.sample(&storage).retained_bytes <= cap_bytes);
    assert!(storage.parser.retained_bytes() <= HaskellParserStorage::max_retained_bytes());
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);
    assert!(storage.diagnostics.capacity() <= DIAGNOSTICS_RETAIN_CAP);
}
