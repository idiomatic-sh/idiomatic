//! O(1) `semantic_edge`, capability, laziness, and bounded-storage verification for `ts_tree`.

use super::adapter::SyntaxTreeTsTreeAdapter;
use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP};
use super::types::TsTreeStorage;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::node::factory as node_factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, NodeLookup, SemanticEdge};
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
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use ryo_language::{ProviderCapabilities, RawNameNormalization};
use ryo_parser_haskell::MAX_RETAINED_CAPACITY;
use std::sync::Arc;
use ryo_language::walk::concepts::lexical_scope::interface_test::{
    NoopLexicalScopeService, ScopedTestConsumer,
};
use ryo_language::walk::concepts::tree_consumer::interface_test::RejectingValidatorConsumer;
use ryo_parser::flat_tree_validator::interface_test::RejectingFlatTreeValidator;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_operators::lexical_scope::factory as lexical_scope_factory;

#[derive(Default)]
struct EdgeConsumer {
    param_decls: usize,
    shadows: usize,
    fn_decls: usize,
}

struct EdgeWalk<'a, T>(&'a mut EdgeConsumer, &'a T);

impl<'a, T> From<(&'a mut EdgeConsumer, &'a T)> for EdgeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut EdgeConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for EdgeConsumer {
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
        = EdgeWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T> TreeWalkServicePort for EdgeWalk<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let var_kind = syntax_types::kind_bits(Kind::Node(Node::Variable));
        let bind_kind = syntax_types::kind_bits(Kind::Node(Node::Bind));
        let fn_kind = syntax_types::kind_bits(Kind::Node(Node::Function));
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());

        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind == var_kind {
                let name = self.1.fact(node, SyntaxProperty::StaticName)?;
                let access = self.1.fact(node, SyntaxProperty::BindingAccess)?;
                if name == SyntaxValue::Text("x".into())
                    && access == SyntaxValue::BindingAccess(BindingAccess::Read)
                {
                    let mut ancs = NodeList(Vec::new());
                    if let NodeLookup::Found(decl) = self.1.semantic_edge_with_ancestors(
                        node,
                        SemanticEdge::Declaration,
                        &mut ancs,
                    ) {
                        assert_eq!(self.1.node(decl).kind, var_kind);
                        assert!(ancs.0.first().copied() == Some(self.1.root()));
                        self.0.param_decls += 1;
                    }
                }
                if name == SyntaxValue::Text("x".into())
                    && access == SyntaxValue::BindingAccess(BindingAccess::Declaration)
                {
                    let mut ancs = NodeList(Vec::new());
                    if let NodeLookup::Found(outer) =
                        self.1
                            .semantic_edge_with_ancestors(node, SemanticEdge::Shadowed, &mut ancs)
                    {
                        assert_eq!(self.1.node(outer).kind, bind_kind);
                        assert!(ancs.0.first().copied() == Some(self.1.root()));
                        self.0.shadows += 1;
                    }
                }
                if name == SyntaxValue::Text("inc".into())
                    && access == SyntaxValue::BindingAccess(BindingAccess::Read)
                    && let NodeLookup::Found(decl) =
                        self.1.semantic_edge(node, SemanticEdge::Declaration)
                {
                    assert_eq!(self.1.node(decl).kind, fn_kind);
                    self.0.fn_decls += 1;
                }
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

fn open_outbound<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut scoped = ScopedTestConsumer::from((consumer, lexical_scope_factory::new(QuietKit)));
    let mut session = P::Session::from((
        adapter,
        TreeSessionContext {
            consumer: &mut scoped,
            storage,
        },
    ));
    session.open_tree(file, source)
}

fn run_semantic_edges() -> Result<&'static str, WalkError> {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
    );
    let mut storage = adapter.storage();
    let mut consumer = EdgeConsumer::default();
    let src = b"module Demo where\nx = 1\ninc x = x\nmain = inc 2\n";
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("Demo.hs"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_ne!(consumer.param_decls, 0);
    assert_ne!(consumer.shadows, 0);
    assert_ne!(consumer.fn_decls, 0);
    Ok("edges_ok")
}

struct WsPresenceConsumer(Flag);
struct WsPresenceWalk<'a, T>(&'a mut WsPresenceConsumer, &'a T);

impl<'a, T> From<(&'a mut WsPresenceConsumer, &'a T)> for WsPresenceWalk<'a, T> {
    fn from((consumer, tree): (&'a mut WsPresenceConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for WsPresenceConsumer {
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
        = WsPresenceWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for WsPresenceWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ws = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        self.0.0 = self.1.has_token_kind(ws);
        Ok(())
    }
}

fn run_whitespace_presence_mask() -> Result<&'static str, WalkError> {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
    );
    let mut storage = adapter.storage();
    let mut tight = WsPresenceConsumer(Flag::Raised);
    assert_eq!(
        open_outbound(
            &adapter,
            &mut tight,
            &mut storage,
            NameText::from("T.hs"),
            ByteSlice::from(b"x=1".as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(tight.0, Flag::Lowered);
    let mut spaced = WsPresenceConsumer(Flag::Lowered);
    assert_eq!(
        open_outbound(
            &adapter,
            &mut spaced,
            &mut storage,
            NameText::from("S.hs"),
            ByteSlice::from(b"x = 1".as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(spaced.0, Flag::Raised);
    Ok("ws_ok")
}

fn run_static_name_capability() -> Result<&'static str, WalkError> {
    let provider = crate::factory::new(
        QuietKit,
        Settings::latest(),
    );
    assert_eq!(
        provider.capabilities().static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
    Ok("cap_ok")
}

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
    From<(
        &'a HaskellAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for HaskellProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a HaskellAdapterProvider<P>,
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
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("haskell"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = HaskellProbeSession<'a, P, C>
    where
        Self: 'a;
}

fn retained_storage_bytes(storage: &TsTreeStorage) -> usize {
    usize::from(storage.parser.retained_capacity())
        .saturating_add(storage.comments.capacity())
        .saturating_add(storage.diagnostics.capacity())
}

const fn storage_cap_bytes() -> usize {
    MAX_RETAINED_CAPACITY
        .saturating_add(COMMENTS_RETAIN_CAP)
        .saturating_add(DIAGNOSTICS_RETAIN_CAP)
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

fn run_probed_laziness_and_bounded_storage() -> Result<&'static str, WalkError> {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let nodes = node_factory::new(kit.clone());
    let adapter = SyntaxTreeTsTreeAdapter::new(
        Settings::latest(),
        kit.clone(),
        nodes,
    );
    let provider = HaskellAdapterProvider(adapter);
    let cap_bytes = storage_cap_bytes();
    let probe = HaskellStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    provider_contract::check_provider_invariants_with_probe(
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
    let status = HaskellProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(
        NameText::from("Many.hs"),
        ByteSlice::from(many_comments.as_bytes()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(consumer.count > COMMENTS_RETAIN_CAP);
    let after_many = probe.sample(&storage).retained_bytes;
    assert!(after_many > 0_usize && after_many <= cap_bytes);
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);

    let unit = "-- oversized line\nf :: Int\nf = 1\n";
    let reps = (256_usize * 1024_usize) / unit.len() + 2_usize;
    let huge = format!("module Huge where\n{}", unit.repeat(reps));
    assert!(huge.len() > 256_usize * 1024_usize);
    let mut huge_consumer = CommentQueryConsumer { count: 0_usize };
    let huge_status = HaskellProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut huge_consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(NameText::from("Huge.hs"), ByteSlice::from(huge.as_bytes()))?;
    assert_eq!(huge_status, SyntaxAcceptance::Accepted);
    assert!(huge_consumer.count > COMMENTS_RETAIN_CAP);
    let after_huge = probe.sample(&storage).retained_bytes;
    assert!(after_huge > 0_usize && after_huge <= cap_bytes);

    let mut tiny_consumer = CommentQueryConsumer { count: 0_usize };
    let tiny_status = HaskellProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut tiny_consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(
        NameText::from("Tiny.hs"),
        ByteSlice::from(b"module Main where\n".as_slice()),
    )?;
    assert_eq!(tiny_status, SyntaxAcceptance::Accepted);
    assert_eq!(tiny_consumer.count, 0_usize);
    assert!(probe.sample(&storage).retained_bytes <= cap_bytes);
    assert!(usize::from(storage.parser.retained_capacity()) <= MAX_RETAINED_CAPACITY);
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);
    assert!(storage.diagnostics.capacity() <= DIAGNOSTICS_RETAIN_CAP);

    for mode in [
        RejectingFlatTreeValidator::RejectTree,
        RejectingFlatTreeValidator::RejectSpans,
    ] {
        let mut rejecting = RejectingValidatorConsumer {
            mode,
            walk_calls: 0_usize,
        };
        let rejected = HaskellProbeSession::from((
            &provider,
            TreeSessionContext {
                consumer: &mut rejecting,
                storage: &mut storage,
            },
        ))
        .open_tree(
            NameText::from("Checked.hs"),
            ByteSlice::from(b"-- note\nmodule Checked where\nx = 1\n".as_slice()),
        );
        assert_eq!(
            rejected,
            Err(WalkError::Library),
            "rejecting DIP validator ({mode:?}) must abort with WalkError::Library"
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
    Ok("probe_ok")
}

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("semantic_edges_resolve_declarations_and_shadowing_in_haskell"),
        word: Word::Succeeds,
        input: || run_semantic_edges,
        expect: Expect::Value("edges_ok"),
    },
    Case {
        name: CaseName("whitespace_token_presence_tracks_actual_gaps_in_haskell"),
        word: Word::Succeeds,
        input: || run_whitespace_presence_mask,
        expect: Expect::Value("ws_ok"),
    },
    Case {
        name: CaseName("capabilities_declare_verbatim_or_backslash_escaped_static_names"),
        word: Word::Succeeds,
        input: || run_static_name_capability,
        expect: Expect::Value("cap_ok"),
    },
    Case {
        name: CaseName("haskell_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || run_probed_laziness_and_bounded_storage,
        expect: Expect::Value("probe_ok"),
    },
];

fn subject(run: Input) -> Result<Value, Failure> {
    run()
}

#[test]
fn succeeds() {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
    );
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
    cases::run(CASES, Word::Succeeds, subject);
}
