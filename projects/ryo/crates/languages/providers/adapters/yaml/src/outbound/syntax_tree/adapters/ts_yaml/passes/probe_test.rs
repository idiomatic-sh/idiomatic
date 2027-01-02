//! Deterministic laziness and bounded-storage telemetry probe test for pure-Rust YAML `ts_yaml`.

use super::super::factory as ts_yaml_factory;
use super::super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP};
use super::super::types::{SourceText, TokenView, TsYamlStorage, YamlNode};
use super::{token_bits, tokens};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{EMPTY_KIND_MASK, TokenSelection};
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
    SyntaxAcceptance,
};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_parser::tree::types::{FlatNode, ParserSource};
use ryo_parser_yaml::{Field, NodeKind, RETAIN_NODE_CAP, Storage};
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
    From<(
        &'a YamlAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for YamlProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a YamlAdapterProvider<P>,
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
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("stream"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = YamlProbeSession<'a, P, C>
    where
        Self: 'a;
}

/// Measure retained element capacity across `TsYamlStorage` (including `ryo_parser_yaml::Storage`).
fn retained_storage_units(storage: &TsYamlStorage) -> usize {
    usize::from(storage.parser.retained_capacity())
        .saturating_add(storage.comments.capacity())
        .saturating_add(storage.diagnostics.capacity())
}

/// Upper bound on retained `TsYamlStorage` element capacity derived directly from parser and adapter caps.
fn storage_cap_units() -> usize {
    let adapter_raw = COMMENTS_RETAIN_CAP.saturating_add(DIAGNOSTICS_RETAIN_CAP);
    usize::from(Storage::retained_elements_cap())
        .saturating_add(adapter_raw.saturating_mul(2_usize))
}

struct YamlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_units: usize,
}

impl ProviderTelemetryProbe<TsYamlStorage> for YamlStorageProbe {
    fn sample(&self, storage: &TsYamlStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: retained_storage_units(storage),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_units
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

#[test]
fn yaml_adapter_satisfies_probed_laziness_and_bounded_storage() {
    assert_eq!(
        size_of::<FlatNode<NodeKind, Field>>(),
        16_usize,
        "FlatNode<NodeKind, Field> must stay compact at 16 bytes"
    );
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let adapter = ts_yaml_factory::new(kit);
    let provider = YamlAdapterProvider(adapter);
    let cap_units = storage_cap_units();
    let probe = YamlStorageProbe {
        lazy_calls,
        cap_units,
    };
    provider_contract::check_provider_invariants_with_probe(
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

    let mut storage = provider.storage();
    assert_eq!(probe.sample(&storage).retained_bytes, 0_usize);

    let many_comments = "- item: 1 # comment\n".repeat(COMMENTS_RETAIN_CAP.saturating_mul(2_usize));
    let mut consumer = CommentQueryConsumer { count: 0_usize };
    let status = YamlProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(
        NameText::from("many.yaml"),
        ByteSlice::from(many_comments.as_bytes()),
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert!(consumer.count > COMMENTS_RETAIN_CAP);
    let after_many = probe.sample(&storage).retained_bytes;
    assert!(after_many > 0_usize && after_many <= cap_units);
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);
    assert!(storage.parser.retained_capacity() <= Storage::retained_elements_cap());

    let unit = "- item: 1 # oversized line\n";
    let reps = RETAIN_NODE_CAP / 3_usize;
    let huge = unit.repeat(reps);
    let mut huge_consumer = CommentQueryConsumer { count: 0_usize };
    let huge_status = YamlProbeSession::from((
        &provider,
        TreeSessionContext {
            consumer: &mut huge_consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(
        NameText::from("huge.yaml"),
        ByteSlice::from(huge.as_bytes()),
    );
    assert_eq!(huge_status, Ok(SyntaxAcceptance::Accepted));
    assert!(storage.parser.retained_capacity() <= Storage::retained_elements_cap());
    assert!(probe.sample(&storage).retained_bytes <= cap_units);
}

#[test]
fn token_queries_and_mask_match_without_whole_file_cache() {
    let yaml = "---\n# lead\na: &anc [1, 2]\nb: *anc\nc: \"hi\"\nd: 'lo'\ne: |\n  body\nf: >\n  fold\n? k\n: v\n...\n";
    let mut storage = Storage::empty();
    let _parsed = storage
        .parse(ParserSource::from(yaml))
        .expect("fixture parses");
    let view = storage.view();
    let mask = token_bits::token_kind_mask(view.present_tokens);
    let token_view = TokenView {
        nodes: view.tree.nodes,
        node_flags: view.node_flags,
        comments: view.comment_spans,
        source: SourceText(yaml),
        present: view.present_tokens,
    };

    let mut all_tokens = Vec::new();
    tokens::file_tokens(token_view, TokenSelection::All, &mut all_tokens);
    assert_ne!(all_tokens.len(), 0_usize);
    for pair in all_tokens.windows(2_usize) {
        if let [lhs, rhs] = pair {
            assert!(
                (lhs.span.start, lhs.span.end) <= (rhs.span.start, rhs.span.end),
                "file_tokens must be sorted by span"
            );
        }
    }
    for tok in [
        Token::DocStart,
        Token::DocEnd,
        Token::LBracket,
        Token::RBracket,
        Token::Comma,
        Token::Colon,
        Token::Question,
        Token::Ampersand,
        Token::Star,
        Token::Pipe,
        Token::Greater,
        Token::SingleQuote,
        Token::DoubleQuote,
        Token::Comment,
    ] {
        let bits = syntax_types::kind_bits(Kind::Token(tok));
        assert_eq!(mask[bits], Flag::Raised);
        assert!(all_tokens.iter().any(|found| found.kind == bits));
    }
    assert_eq!(
        mask[syntax_types::kind_bits(Kind::Token(Token::LBrace))],
        Flag::Lowered
    );

    let comment_bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
    let mut comment_only_mask = EMPTY_KIND_MASK;
    comment_only_mask.extend([comment_bits]);
    let mut only_comments = Vec::new();
    tokens::file_tokens(
        token_view,
        TokenSelection::Only(comment_only_mask),
        &mut only_comments,
    );
    assert_eq!(only_comments.len(), 1_usize);
    assert_eq!(only_comments[0].kind, comment_bits);

    let seq_start = yaml.find('[').expect("bracket offset");
    let seq_end = yaml.find(']').expect("close bracket offset") + 1_usize;
    let mut seq_toks = Vec::new();
    tokens::span_tokens(
        token_view,
        YamlNode(0_u32),
        ByteSpan {
            start: Offset::from(u32::try_from(seq_start).expect("u32")),
            end: Offset::from(u32::try_from(seq_end).expect("u32")),
        },
        TokenSelection::SignificantOnly,
        &mut seq_toks,
    );
    assert_eq!(seq_toks.len(), 3_usize);

    let mut root_sig = Vec::new();
    tokens::direct_tokens(
        token_view,
        YamlNode(0_u32),
        TokenSelection::SignificantOnly,
        &mut root_sig,
    );
    assert_eq!(root_sig.len(), 0_usize);
}
