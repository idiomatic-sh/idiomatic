//! Contract, laziness, bounded-storage, and unit proofs for `SyntaxTreeJsoncTreeAdapter`.

use super::adapter::SyntaxTreeJsoncTreeAdapter;
use super::types::{JsonNode, JsonTreeStorage};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, NodeList, SyntaxFactBytesView, SyntaxToken, SyntaxTokenList, TokenSelection,
    TokenSignificance,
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
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use ryo_language::{ProviderCapabilities, RawNameNormalization};
use ryo_parser::tree::types::FlatNode;
use ryo_parser_json::{Field, NodeKind, RETAIN_NODE_CAP};
use std::sync::Arc;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::{
    RejectingValidatorConsumer, TestFlatTreeValidator,
};
use ryo_parser::flat_tree_validator::interface_test::RejectingFlatTreeValidator;

macro_rules! impl_tree_consumer {
    ($consumer:ty, $walk:ident) => {
        impl<'a, T> From<(&'a mut $consumer, &'a T)> for $walk<'a, T> {
            fn from((consumer, tree): (&'a mut $consumer, &'a T)) -> Self {
                Self(consumer, tree)
            }
        }
        impl TreeConsumerServicePort for $consumer {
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
                = $walk<'a, T>
            where
                Self: 'a;
            type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
                = NoopLexicalWalk
            where
                Self: 'a;
        }
    };
}

#[derive(Default)]
struct NoopConsumer {
    visited: usize,
}
struct NoopWalk<'a, T>(&'a mut NoopConsumer, &'a T);
impl_tree_consumer!(NoopConsumer, NoopWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NoopWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let _facts = self.1.node(self.1.root());
        self.0.visited += 1_usize;
        Ok(())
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
    let status = P::Session::from((
        adapter,
        TreeSessionContext {
            consumer: &mut consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(file, source)?;
    if status == SyntaxAcceptance::Accepted {
        assert_eq!(consumer.visited, 1_usize);
    }
    Ok(status)
}

fn open_with_storage<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    P::Session::from((adapter, TreeSessionContext { consumer, storage }))
        .open_tree(NameText::from(file), ByteSlice::from(source))
}

#[derive(Default)]
struct InspectConsumer {
    decoded_strings: Vec<String>,
    pointers: Vec<String>,
}
struct InspectWalk<'a, T>(&'a mut InspectConsumer, &'a T);
impl_tree_consumer!(InspectConsumer, InspectWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for InspectWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let decoded_fact = self.1.fact_bytes(node, SyntaxProperty::StringDecoded)?;
            if let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&decoded_fact) {
                self.0
                    .decoded_strings
                    .push(String::from_utf8_lossy(<&[u8]>::from(bytes)).into_owned());
            }
            let ptr_fact = self.1.fact_bytes(node, SyntaxProperty::QualifiedName)?;
            if let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&ptr_fact) {
                let ptr = String::from_utf8_lossy(<&[u8]>::from(bytes)).into_owned();
                if let Ok(SyntaxValue::Text(fact_ptr)) =
                    self.1.fact(node, SyntaxProperty::QualifiedName)
                {
                    assert_eq!(ptr.as_str(), fact_ptr.as_str());
                }
                self.0.pointers.push(ptr);
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.0.iter().rev().copied());
        }
        Ok(())
    }
}

fn check_flat_parser_escapes_and_pointers() -> Result<SyntaxAcceptance, WalkError> {
    assert_eq!(size_of::<FlatNode<NodeKind, Field>>(), 16_usize);
    assert_eq!(size_of::<JsonNode>(), 4_usize);
    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = InspectConsumer::default();
    let sample = br#"{"a/b~c": ["hello\nworld", "\uD83D\uDE00", 42], "k\"2": true}"#;
    let status = open_with_storage(&adapter, &mut consumer, &mut storage, "test.json", sample)?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    for expected in ["a/b~c", "hello\nworld", "😀", "k\"2"] {
        assert!(consumer.decoded_strings.iter().any(|s| s == expected));
    }
    for expected in ["/a~1b~0c/0", "/a~1b~0c/1", "/a~1b~0c/2", "/k\"2"] {
        assert!(consumer.pointers.iter().any(|p| p == expected));
    }
    for bad in [
        b"// comment\n{}".as_slice(),
        b"{\"a\": 1,}".as_slice(),
        b"[1, 2,]".as_slice(),
        b"   ".as_slice(),
        b"{\"a\": \"line\nbreak\"}".as_slice(),
        b"{\"a\": \"\\uD800\"}".as_slice(),
        b"{\"a\": \"\\uDC00\"}".as_slice(),
        b"{\"a\": 01}".as_slice(),
        b"{\"a\": 1.}".as_slice(),
        b"{\"a\": 1e}".as_slice(),
    ] {
        assert_eq!(
            open_outbound(
                &adapter,
                NameText::from("strict.json"),
                ByteSlice::from(bad)
            ),
            Err(WalkError::Rejected)
        );
    }
    for ok in [
        b"// comment\n{\"a\": 1, /* block */ }".as_slice(),
        b"[1, 2,]".as_slice(),
        b"  /* empty jsonc */  ".as_slice(),
    ] {
        assert_eq!(
            open_outbound(&adapter, NameText::from("ok.jsonc"), ByteSlice::from(ok)),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    Ok(SyntaxAcceptance::Accepted)
}

fn check_strict_rfc8259_whitespace() -> Result<SyntaxAcceptance, WalkError> {
    let adapter = super::factory::new(QuietKit);
    for ok in [
        "[ \t\r\n1]",
        " \t\r\n{\"a\"\t:\r\n1}\n ",
        "[\u{0020}\u{0009}\u{000A}\u{000D}true]",
    ] {
        assert_eq!(
            open_outbound(
                &adapter,
                NameText::from("strict.json"),
                ByteSlice::from(ok.as_bytes())
            ),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    for bad in [
        "[\x0b1]",
        "[\x0c1]",
        "[\u{00A0}1]",
        "[\u{FEFF}1]",
        "[\u{2000}1]",
        "\x0b1",
        "1\x0c",
        "\u{00A0}1",
        "1\u{00A0}",
    ] {
        assert_eq!(
            open_outbound(
                &adapter,
                NameText::from("strict.json"),
                ByteSlice::from(bad.as_bytes())
            ),
            Err(WalkError::Rejected)
        );
    }
    Ok(SyntaxAcceptance::Accepted)
}

#[derive(Default)]
struct MaskConsumer {
    ws: Option<Flag>,
    colon: Option<Flag>,
    comment: Option<Flag>,
}
struct MaskWalk<'a, T>(&'a mut MaskConsumer, &'a T);
impl_tree_consumer!(MaskConsumer, MaskWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for MaskWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.ws = Some(
            self.1
                .has_token_kind(syntax_types::kind_bits(Kind::Extra(Extra::Ws))),
        );
        self.0.colon = Some(
            self.1
                .has_token_kind(syntax_types::kind_bits(Kind::Token(Token::Colon))),
        );
        self.0.comment = Some(
            self.1
                .has_token_kind(syntax_types::kind_bits(Kind::Token(Token::LineComment))),
        );
        Ok(())
    }
}

fn fact_utf8<T: SyntaxTreeServicePort>(
    tree: &T,
    node: T::Node,
    prop: SyntaxProperty,
) -> Result<String, WalkError> {
    let fact = tree.fact_bytes(node, prop)?;
    let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&fact) else {
        panic!("expected {prop:?} fact_bytes");
    };
    Ok(str::from_utf8(<&[u8]>::from(bytes))
        .expect("utf8")
        .to_owned())
}

fn check_whitespace_token_mask() -> Result<SyntaxAcceptance, WalkError> {
    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();
    let (lo, hi) = (Flag::Lowered, Flag::Raised);
    let table = [
        ("compact.json", "{\"a\":1}", lo, hi, lo),
        ("internal.json", "{\"a\": 1}", hi, hi, lo),
        ("leading.json", " {\"a\":1}", hi, hi, lo),
        ("trailing.json", "{\"a\":1}\n", hi, hi, lo),
        ("empty.jsonc", "", lo, lo, lo),
        ("ws_only.jsonc", "  \t\n", hi, lo, lo),
        ("comment_only.jsonc", "//note", lo, lo, hi),
        ("comment_nl.jsonc", "//note\n", hi, lo, hi),
    ];
    for (file, src, expect_ws, expect_colon, expect_comment) in table {
        let mut consumer = MaskConsumer::default();
        assert_eq!(
            open_with_storage(&adapter, &mut consumer, &mut storage, file, src.as_bytes()),
            Ok(SyntaxAcceptance::Accepted)
        );
        assert_eq!(consumer.ws, Some(expect_ws));
        assert_eq!(consumer.colon, Some(expect_colon));
        assert_eq!(consumer.comment, Some(expect_comment));
    }
    Ok(SyntaxAcceptance::Accepted)
}

#[derive(Default)]
struct DeepTokenConsumer {
    file_tokens: Vec<SyntaxToken>,
    root_array_direct: Vec<SyntaxToken>,
    inner_span_tokens: Vec<SyntaxToken>,
}
struct DeepTokenWalk<'a, T>(&'a mut DeepTokenConsumer, &'a T);
impl_tree_consumer!(DeepTokenConsumer, DeepTokenWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DeepTokenWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut file_tokens = SyntaxTokenList(core::mem::take(&mut self.0.file_tokens));
        self.1.file_tokens(TokenSelection::All, &mut file_tokens);
        self.0.file_tokens = file_tokens.0;
        let mut kids = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut kids);
        let root_array = kids.0[0];
        let mut root_array_direct = SyntaxTokenList(core::mem::take(&mut self.0.root_array_direct));
        self.1
            .tokens(root_array, TokenSelection::All, &mut root_array_direct);
        self.0.root_array_direct = root_array_direct.0;
        kids.0.clear();
        self.1.children(root_array, &mut kids);
        let inner_array = kids.0[0];
        let inner_span = self.1.node(inner_array).span;
        let mut inner_span_tokens = SyntaxTokenList(core::mem::take(&mut self.0.inner_span_tokens));
        self.1.span_tokens(
            inner_array,
            inner_span,
            TokenSelection::All,
            &mut inner_span_tokens,
        );
        self.0.inner_span_tokens = inner_span_tokens.0;
        Ok(())
    }
}

fn check_deep_nested_tokens() -> Result<SyntaxAcceptance, WalkError> {
    let depth = 2_000_usize;
    let mut src = String::with_capacity(depth * 2_usize + 1_usize);
    for _ in 0_usize..depth {
        src.push('[');
    }
    src.push('0');
    for _ in 0_usize..depth {
        src.push(']');
    }
    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = DeepTokenConsumer::default();
    assert_eq!(
        open_with_storage(
            &adapter,
            &mut consumer,
            &mut storage,
            "deep.json",
            src.as_bytes()
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let open_b = syntax_types::kind_bits(Kind::Token(Token::OpenBracket));
    let close_b = syntax_types::kind_bits(Kind::Token(Token::CloseBracket));
    let num_lit = syntax_types::kind_bits(Kind::Token(Token::NumberLit));
    assert_eq!(consumer.file_tokens.len(), depth * 2_usize + 1_usize);
    assert_eq!(consumer.file_tokens[0].kind, open_b);
    assert_eq!(consumer.file_tokens[depth].kind, num_lit);
    assert_eq!(consumer.file_tokens[depth * 2_usize].kind, close_b);
    for pair in consumer.file_tokens.windows(2_usize) {
        if let [prev, next] = pair {
            assert!(u32::from(prev.span.end) <= u32::from(next.span.start));
        }
    }
    assert_eq!(consumer.root_array_direct.len(), 2_usize);
    assert_eq!(consumer.inner_span_tokens.len(), depth * 2_usize - 1_usize);
    Ok(SyntaxAcceptance::Accepted)
}

#[derive(Default)]
struct ReentrantConsumer {
    pairs: Vec<(String, String, String, String)>,
}
struct ReentrantWalk<'a, T>(&'a mut ReentrantConsumer, &'a T);
impl_tree_consumer!(ReentrantConsumer, ReentrantWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ReentrantWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut kids = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut kids);
        let obj = kids.0[0];
        kids.0.clear();
        self.1.children(obj, &mut kids);
        let (m0, m1) = (kids.0[0], kids.0[1]);
        let (mut m0_kids, mut m1_kids) = (NodeList(Vec::new()), NodeList(Vec::new()));
        self.1.children(m0, &mut m0_kids);
        self.1.children(m1, &mut m1_kids);
        let (s0, s1) = (m0_kids.0[1], m1_kids.0[1]);
        let outer_str = fact_utf8(self.1, s0, SyntaxProperty::StringDecoded)?;
        let inner_str = fact_utf8(self.1, s1, SyntaxProperty::StringDecoded)?;
        let p0_str = fact_utf8(self.1, m0, SyntaxProperty::QualifiedName)?;
        let p1_str = fact_utf8(self.1, m1, SyntaxProperty::QualifiedName)?;
        self.0.pairs.push((outer_str, inner_str, p0_str, p1_str));
        Ok(())
    }
}

fn check_reentrant_fact_bytes() -> Result<SyntaxAcceptance, WalkError> {
    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = ReentrantConsumer::default();
    let sample = br#"{"k/1": "hello\nworld", "k~2": "tab\there"}"#;
    let status = open_with_storage(
        &adapter,
        &mut consumer,
        &mut storage,
        "reentrant.json",
        sample,
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(
        consumer.pairs,
        vec![(
            "hello\nworld".to_owned(),
            "tab\there".to_owned(),
            "/k~11".to_owned(),
            "/k~02".to_owned(),
        )]
    );
    Ok(SyntaxAcceptance::Accepted)
}

#[derive(Default)]
struct WsEnumConsumer {
    has_ws: Option<Flag>,
    file_ws: Vec<SyntaxToken>,
    span_ws: Vec<SyntaxToken>,
    direct_ws: Vec<SyntaxToken>,
    file_all: Vec<SyntaxToken>,
    file_sig: Vec<SyntaxToken>,
}
struct WsEnumWalk<'a, T>(&'a mut WsEnumConsumer, &'a T);
impl_tree_consumer!(WsEnumConsumer, WsEnumWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for WsEnumWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Ws));
        let mut ws_mask = EMPTY_KIND_MASK;
        ws_mask.extend([ws_kind]);
        let ws_only = TokenSelection::Only(ws_mask);
        self.0.has_ws = Some(self.1.has_token_kind(ws_kind));
        let mut file_ws = SyntaxTokenList(core::mem::take(&mut self.0.file_ws));
        let mut file_all = SyntaxTokenList(core::mem::take(&mut self.0.file_all));
        let mut file_sig = SyntaxTokenList(core::mem::take(&mut self.0.file_sig));
        let mut span_ws = SyntaxTokenList(core::mem::take(&mut self.0.span_ws));
        let mut direct_ws = SyntaxTokenList(core::mem::take(&mut self.0.direct_ws));
        self.1.file_tokens(ws_only, &mut file_ws);
        self.1.file_tokens(TokenSelection::All, &mut file_all);
        self.1
            .file_tokens(TokenSelection::SignificantOnly, &mut file_sig);
        let mut kids = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut kids);
        let array = kids.0[0];
        let array_span = self.1.node(array).span;
        self.1.span_tokens(array, array_span, ws_only, &mut span_ws);
        self.1.tokens(array, ws_only, &mut direct_ws);
        self.0.file_ws = file_ws.0;
        self.0.file_all = file_all.0;
        self.0.file_sig = file_sig.0;
        self.0.span_ws = span_ws.0;
        self.0.direct_ws = direct_ws.0;
        Ok(())
    }
}

fn check_whitespace_enumeration() -> Result<SyntaxAcceptance, WalkError> {
    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = WsEnumConsumer::default();
    let status = open_with_storage(&adapter, &mut consumer, &mut storage, "ws.json", b"[ 1 ]")?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Ws));
    assert_eq!(consumer.has_ws, Some(Flag::Raised));
    let spans = |toks: &[SyntaxToken]| -> Vec<(u32, u32)> {
        toks.iter()
            .map(|tok| {
                assert_eq!(tok.kind, ws_kind);
                assert_eq!(tok.significance, TokenSignificance::Trivia);
                (u32::from(tok.span.start), u32::from(tok.span.end))
            })
            .collect()
    };
    let expected = vec![(1_u32, 2_u32), (3_u32, 4_u32)];
    assert_eq!(spans(&consumer.file_ws), expected);
    assert_eq!(spans(&consumer.span_ws), expected);
    assert_eq!(spans(&consumer.direct_ws), expected);
    assert_eq!(consumer.file_all.len(), 5_usize);
    assert_eq!(consumer.file_sig.len(), 3_usize);
    assert!(consumer.file_sig.iter().all(|tok| tok.kind != ws_kind));
    Ok(SyntaxAcceptance::Accepted)
}

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();
    fn enter(&self, point: PointName) -> Self::Start {
        if <&str>::from(point).ends_with(".comments") {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }
    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct JsonAdapterProvider<P>(P);
struct JsonProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a JsonAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for JsonProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a JsonAdapterProvider<P>,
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
    for JsonProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for JsonAdapterProvider<P> {
    type Storage = P::Storage;
    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }
    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("json-text"));
        vocab
    }
    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = JsonProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct JsonStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<JsonTreeStorage> for JsonStorageProbe {
    fn sample(&self, storage: &JsonTreeStorage) -> StorageTelemetry {
        let retained_bytes = usize::from(storage.parser.retained_capacity())
            .saturating_mul(size_of::<FlatNode<NodeKind, Field>>());
        StorageTelemetry {
            retained_bytes,
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }
    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

fn check_probed_laziness_and_storage() -> Result<SyntaxAcceptance, WalkError> {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let adapter = SyntaxTreeJsoncTreeAdapter::new(kit);
    let provider = JsonAdapterProvider(adapter);
    let cap_bytes = RETAIN_NODE_CAP.saturating_mul(size_of::<FlatNode<NodeKind, Field>>());
    let probe = JsonStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    let mut storage = provider.storage();
    for (file, body) in [
        ("strict.json", br#"{"ok": true}"#.as_slice()),
        ("relaxed.jsonc", br#"// comment\n{"ok": true,}"#.as_slice()),
    ] {
        let mut rejecting = RejectingValidatorConsumer {
            mode: RejectingFlatTreeValidator::RejectTree,
            walk_calls: 0_usize,
        };
        let rejected = JsonProbeSession::from((
            &provider,
            TreeSessionContext {
                consumer: &mut rejecting,
                storage: &mut storage,
            },
        ))
        .open_tree(NameText::from(file), ByteSlice::from(body));
        assert_eq!(
            rejected,
            Err(WalkError::Library),
            "rejecting DIP validator on {file} must abort with WalkError::Library"
        );
        assert_eq!(
            rejecting.walk_calls, 0_usize,
            "rejecting DIP validator on {file} must abort before walking"
        );
    }
    let mut recovery = NoopConsumer::default();
    let recovered = JsonProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut recovery,
            storage: &mut storage,
        },
    ))
    .open_tree(
        NameText::from("recovery.json"),
        ByteSlice::from(br#"{"ok": true}"#.as_slice()),
    )?;
    assert_eq!(recovered, SyntaxAcceptance::Accepted);
    assert_eq!(recovery.visited, 1_usize);
    provider_contract::check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "data.json",
            tiny: "{}\n",
            prefix: "[\n",
            unit: "  {\"key\": \"val\", \"num\": 42}",
            separator: ",\n",
            suffix: "\n]\n",
        },
        &probe,
    );
    Ok(SyntaxAcceptance::Accepted)
}

#[derive(Clone, Copy)]
enum Input {
    Open(&'static str, &'static [u8]),
    StaticNameCapabilities,
    FlatParserEscapesAndPointers,
    StrictRfc8259Whitespace,
    WhitespaceTokenMask,
    DeepNestedTokens,
    ReentrantFactBytes,
    WhitespaceEnumeration,
    ProbedLazinessAndStorage,
}

type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_json_document"),
        word: Word::Succeeds,
        input: || Input::Open("valid.json", br#"{"ok": true}"#),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("capabilities_declare_verbatim_or_backslash_escaped_static_names"),
        word: Word::Succeeds,
        input: || Input::StaticNameCapabilities,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("flat_parser_decodes_escapes_surrogates_pointers_and_rejects_malformed"),
        word: Word::Succeeds,
        input: || Input::FlatParserEscapesAndPointers,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("strict_json_enforces_rfc_8259_whitespace_only"),
        word: Word::Succeeds,
        input: || Input::StrictRfc8259Whitespace,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("whitespace_token_mask_contract"),
        word: Word::Succeeds,
        input: || Input::WhitespaceTokenMask,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("file_tokens_and_span_tokens_scale_linearly_on_deep_nested_arrays"),
        word: Word::Succeeds,
        input: || Input::DeepNestedTokens,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("with_fact_bytes_allows_reentrant_calls_on_escaped_strings_and_pointers"),
        word: Word::Succeeds,
        input: || Input::ReentrantFactBytes,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("whitespace_presence_matches_file_and_span_token_enumeration"),
        word: Word::Succeeds,
        input: || Input::WhitespaceEnumeration,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("json_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || Input::ProbedLazinessAndStorage,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || Input::Open("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_malformed_json"),
        word: Word::Refuses,
        input: || Input::Open("broken.json", b"{bad"),
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Open(file, source) => {
            let adapter = super::factory::new(QuietKit);
            open_outbound(&adapter, NameText::from(file), ByteSlice::from(source))
        }
        Input::StaticNameCapabilities => {
            let provider = crate::factory::new(QuietKit);
            assert_eq!(
                provider.capabilities().static_name_raw_bytes,
                RawNameNormalization::VerbatimOrBackslashEscaped
            );
            Ok(SyntaxAcceptance::Accepted)
        }
        Input::FlatParserEscapesAndPointers => check_flat_parser_escapes_and_pointers(),
        Input::StrictRfc8259Whitespace => check_strict_rfc8259_whitespace(),
        Input::WhitespaceTokenMask => check_whitespace_token_mask(),
        Input::DeepNestedTokens => check_deep_nested_tokens(),
        Input::ReentrantFactBytes => check_reentrant_fact_bytes(),
        Input::WhitespaceEnumeration => check_whitespace_enumeration(),
        Input::ProbedLazinessAndStorage => check_probed_laziness_and_storage(),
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
