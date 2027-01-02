//! Contract, scaling, token-buffer, and telemetry proofs for `SyntaxTreeHtml5gumTreeAdapter`.

use super::adapter::{HtmlGumSink, HtmlTreeSessionService, SyntaxTreeHtml5gumTreeAdapter};
use super::constants::{RETAIN_DIAG_CAP, RETAIN_NODE_CAP, RETAIN_SLAB_BYTES, RETAIN_TOKEN_CAP};
use super::passes::{arena_ops, bindings, parse, parse_state};
use super::types::{ArenaNode, ArenaNodeKind, HtmlSlice, HtmlTreeStorage, SourceText};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::fmt::Write as _;
use core::sync::atomic::{AtomicUsize, Ordering};
use html5gum::Tokenizer;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, MaskAvailability, NodeList, SyntaxToken, SyntaxTokenList, TokenSelection,
};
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
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, Offset, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use ryo_language::{ProviderCapabilities, RawNameNormalization};
use std::sync::Arc;
use std::thread::Builder as ThreadBuilder;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

#[derive(Default)]
struct NoopConsumer {
    visited: usize,
}

struct NoopWalk<'a, T>(&'a mut NoopConsumer, &'a T);

impl<'a, T> From<(&'a mut NoopConsumer, &'a T)> for NoopWalk<'a, T> {
    fn from((consumer, tree): (&'a mut NoopConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for NoopConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = NoopWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NoopWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let _facts = self.1.node(root);
        self.0.visited += 1_usize;
        Ok(())
    }
}

struct TokenProbe {
    saw_start_tag: Flag,
    masks_supported: Flag,
    tok_count: usize,
}

struct TokenProbeWalk<'a, T>(&'a mut TokenProbe, &'a T);

impl<'a, T> From<(&'a mut TokenProbe, &'a T)> for TokenProbeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut TokenProbe, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for TokenProbe {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = TokenProbeWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for TokenProbeWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let start_tag = syntax_types::kind_bits(Kind::Token(Token::StartTag));
        let masks = self.1.token_kind_masks();
        self.0.masks_supported = if masks.availability == MaskAvailability::Supported {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.0.saw_start_tag = self.1.has_token_kind(start_tag);
        let mut kids = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut kids);
        let mut toks = SyntaxTokenList(Vec::new());
        for kid in kids.0 {
            self.1.tokens(kid, TokenSelection::All, &mut toks);
        }
        self.0.tok_count = toks.0.len();
        Ok(())
    }
}

struct SpanTokenAudit {
    div_all: Vec<SyntaxToken>,
    div_sig: Vec<SyntaxToken>,
    div_tags: Vec<SyntaxToken>,
    file_all: Vec<SyntaxToken>,
}

struct SpanWalk<'a, T>(&'a mut SpanTokenAudit, &'a T);

impl<'a, T> From<(&'a mut SpanTokenAudit, &'a T)> for SpanWalk<'a, T> {
    fn from((consumer, tree): (&'a mut SpanTokenAudit, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for SpanTokenAudit {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = SpanWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for SpanWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let elem_kind = syntax_types::kind_bits(Kind::Node(Node::Element));
        let start_tag = syntax_types::kind_bits(Kind::Token(Token::StartTag));
        let mut only_start = EMPTY_KIND_MASK;
        only_start.extend([start_tag]);

        let mut file_all = SyntaxTokenList(core::mem::take(&mut self.0.file_all));
        self.1.file_tokens(TokenSelection::All, &mut file_all);
        self.0.file_all = file_all.0;
        let mut div_all = SyntaxTokenList(core::mem::take(&mut self.0.div_all));
        let mut div_sig = SyntaxTokenList(core::mem::take(&mut self.0.div_sig));
        let mut div_tags = SyntaxTokenList(core::mem::take(&mut self.0.div_tags));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == elem_kind
                && self.1.fact(node, SyntaxProperty::StaticName)? == SyntaxValue::Text("div".into())
            {
                let span = self.1.node(node).span;
                self.1
                    .span_tokens(node, span, TokenSelection::All, &mut div_all);
                self.1
                    .span_tokens(node, span, TokenSelection::SignificantOnly, &mut div_sig);
                self.1
                    .span_tokens(node, span, TokenSelection::Only(only_start), &mut div_tags);
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.0.iter().rev().copied());
        }
        self.0.div_all = div_all.0;
        self.0.div_sig = div_sig.0;
        self.0.div_tags = div_tags.0;
        Ok(())
    }
}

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
    From<(
        &'a HtmlAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for HtmlProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a HtmlAdapterProvider<P>,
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
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("document"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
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
            .saturating_add(storage.arena.slab.0.capacity())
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

fn open_outbound<P>(
    adapter: &P,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut consumer = NoopConsumer::default();
    let status = {
        let mut session = P::Session::from((
            adapter,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        session.open_tree(file, source)?
    };
    if status == SyntaxAcceptance::Accepted {
        assert_eq!(consumer.visited, 1_usize);
    }
    Ok(status)
}

#[derive(Clone, Copy)]
enum Scenario {
    OpenFile(&'static str, &'static [u8]),
    NormalizedStaticNames,
    SinglePassTokensTrim,
    DeepNestedIdsLinearAncestors,
    SpanTokensBinarySearch,
    ProbedLazinessAndStorage,
}

type Input = Scenario;
type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_html_document"),
        word: Word::Succeeds,
        input: || Scenario::OpenFile("page.html", b"<!doctype html><html><body></body></html>"),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("capabilities_keep_normalized_static_names"),
        word: Word::Succeeds,
        input: || Scenario::NormalizedStaticNames,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("single_pass_tokens_and_masks_trim_after_walk"),
        word: Word::Succeeds,
        input: || Scenario::SinglePassTokensTrim,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("deep_nested_ids_use_linear_parent_linked_ancestor_table"),
        word: Word::Succeeds,
        input: || Scenario::DeepNestedIdsLinearAncestors,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("span_tokens_uses_binary_search_over_flat_token_buffer"),
        word: Word::Succeeds,
        input: || Scenario::SpanTokensBinarySearch,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("html_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || Scenario::ProbedLazinessAndStorage,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || Scenario::OpenFile("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_invalid_utf8_html"),
        word: Word::Refuses,
        input: || Scenario::OpenFile("bad.html", &[0xff_u8, 0xfe_u8]),
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn verify_single_pass_tokens_trim() {
    let mut large_html = String::from("<html><body>");
    for _ in 0_usize..2_500_usize {
        large_html.push_str("<div>x</div>");
    }
    large_html.push_str("</body></html>");

    let adapter = SyntaxTreeHtml5gumTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();

    let mut probe = TokenProbe {
        saw_start_tag: Flag::Lowered,
        masks_supported: Flag::Lowered,
        tok_count: 0_usize,
    };
    {
        let mut session = HtmlTreeSessionService::from((
            &adapter,
            TreeSessionContext {
                consumer: &mut probe,
                storage: &mut storage,
            },
        ));
        assert_eq!(
            session.open_tree(
                NameText::from("page.html"),
                ByteSlice::from(large_html.as_bytes()),
            ),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    assert_eq!(probe.masks_supported, Flag::Raised);
    assert_eq!(probe.saw_start_tag, Flag::Raised);
    assert!(probe.tok_count > 0_usize);
    assert_eq!(storage.arena.nodes.len(), 0_usize);
    assert!(storage.arena.nodes.capacity() <= RETAIN_NODE_CAP);
    assert_eq!(storage.arena.tokens.spans.len(), 0_usize);
    assert!(storage.arena.tokens.spans.capacity() <= RETAIN_TOKEN_CAP);
    assert!(storage.arena.tokens.meta.capacity() <= RETAIN_TOKEN_CAP);
}

fn verify_deep_nested_ids() {
    const DEPTH: usize = 5_000_usize;
    let mut html = String::with_capacity(DEPTH * 22_usize + 64_usize);
    html.push_str("<!doctype html><html><body>");
    for idx in 0_usize..DEPTH {
        write!(html, "<div id=\"d{idx}\">").expect("write open div");
    }
    html.push_str("leaf");
    for _ in 0_usize..DEPTH {
        html.push_str("</div>");
    }
    html.push_str("</body></html>");

    let handle = ThreadBuilder::new()
        .name(String::from("html-deep-5000"))
        .stack_size(512_usize * 1_024_usize)
        .spawn(move || {
            let mut arena = arena_ops::empty_arena();
            let src_len = Offset::from(u32::try_from(html.len()).expect("len fits u32"));
            parse::prepare_document_root(src_len, &mut arena);
            let sink = HtmlGumSink::from(parse_state::create_builder(
                SourceText(&html),
                Offset::from(0_u32),
                &mut arena,
            ));
            let finished = Tokenizer::new_with_emitter(html.as_str(), sink).finish();
            assert_eq!(finished, Ok(()), "in-memory &str reader is infallible");
            let table = bindings::collect_id_bindings(&arena, SourceText(&html));
            assert_eq!(table.decls.len(), DEPTH);
            assert!(
                table.ancestors.len() <= DEPTH + 16_usize,
                "parent-linked ancestor table must be O(D), got {} entries for depth {DEPTH}",
                table.ancestors.len()
            );

            let deepest = &table.decls[DEPTH - 1_usize];
            let mut ancestors = Vec::new();
            bindings::collect_decl_ancestors(&table, deepest, &mut ancestors);
            assert_eq!(ancestors.len(), DEPTH + 2_usize);
            assert_eq!(
                arena.nodes[arena_ops::node_index(ancestors[0].idx).expect("doc").0].kind,
                ArenaNodeKind::Document
            );
            assert_eq!(
                arena_ops::resolve_text(
                    arena.nodes[arena_ops::node_index(ancestors[1].idx).expect("html").0].name,
                    SourceText(&html),
                    &arena.slab,
                ),
                Ok(HtmlSlice("html"))
            );
            assert_eq!(
                arena_ops::resolve_text(
                    arena.nodes[arena_ops::node_index(ancestors[2].idx).expect("body").0].name,
                    SourceText(&html),
                    &arena.slab,
                ),
                Ok(HtmlSlice("body"))
            );
            assert_eq!(
                arena_ops::resolve_text(
                    arena.nodes[arena_ops::node_index(ancestors[DEPTH + 1_usize].idx)
                        .expect("div")
                        .0]
                        .name,
                    SourceText(&html),
                    &arena.slab,
                ),
                Ok(HtmlSlice("div"))
            );
        })
        .expect("spawn deep html thread");
    handle.join().expect("deep html thread succeeds");
}

fn verify_span_tokens_binary_search() {
    let html = b"<!doctype html><html><body><div><!-- c --><p>hi</p><span>ok</span></div><p>after</p></body></html>";
    let adapter = SyntaxTreeHtml5gumTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let mut audit = SpanTokenAudit {
        div_all: Vec::new(),
        div_sig: Vec::new(),
        div_tags: Vec::new(),
        file_all: Vec::new(),
    };
    let mut session = HtmlTreeSessionService::from((
        &adapter,
        TreeSessionContext {
            consumer: &mut audit,
            storage: &mut storage,
        },
    ));
    assert_eq!(
        session.open_tree(
            NameText::from("tokens.html"),
            ByteSlice::from(html.as_slice())
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(audit.file_all.len() > audit.div_all.len());
    assert_eq!(audit.div_all.len(), 9_usize);
    assert_eq!(audit.div_sig.len(), 8_usize);
    assert_eq!(audit.div_tags.len(), 3_usize);
    for pair in audit.div_all.windows(2_usize) {
        if let [first, second] = pair {
            assert!(first.span.end <= second.span.start);
        }
    }
}

fn verify_probed_laziness_and_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = SyntaxTreeHtml5gumTreeAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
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
    provider_contract::check_provider_invariants_with_probe(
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

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::OpenFile(file, source) => {
            let adapter = super::factory::new(QuietKit);
            open_outbound(&adapter, NameText::from(file), ByteSlice::from(source))
        }
        Scenario::NormalizedStaticNames => {
            let provider = crate::factory::new(QuietKit);
            assert_eq!(
                provider.capabilities().static_name_raw_bytes,
                RawNameNormalization::Normalized
            );
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::SinglePassTokensTrim => {
            verify_single_pass_tokens_trim();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::DeepNestedIdsLinearAncestors => {
            verify_deep_nested_ids();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::SpanTokensBinarySearch => {
            verify_span_tokens_binary_search();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::ProbedLazinessAndStorage => {
            verify_probed_laziness_and_storage();
            Ok(SyntaxAcceptance::Accepted)
        }
    }
}

#[test]
fn succeeds() {
    let adapter = super::factory::new(QuietKit);
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
