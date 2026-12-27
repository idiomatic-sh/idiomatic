//! Deterministic laziness and bounded-storage telemetry probe test for pure-Rust YAML `ts_yaml`.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP};
use super::types::{FlatYamlNode, TsYamlStorage};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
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
use ryo_parser::ParserStorageServicePort as _;
use ryo_parser_yaml::{RETAIN_NODE_CAP, YamlStorage};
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

/// Measure actual heap capacity retained by `TsYamlStorage` (including `ryo_parser_yaml::YamlStorage`).
fn retained_storage_bytes(storage: &TsYamlStorage) -> usize {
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

/// Upper bound on retained `TsYamlStorage` bytes derived directly from parser and adapter retain caps.
const fn storage_cap_bytes() -> usize {
    let adapter_raw = COMMENTS_RETAIN_CAP
        .saturating_mul(size_of::<RawComment>())
        .saturating_add(DIAGNOSTICS_RETAIN_CAP.saturating_mul(size_of::<ByteSpan>()));
    YamlStorage::retained_bytes_cap().saturating_add(adapter_raw.saturating_mul(2_usize))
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

    // Fresh storage starts at zero retained bytes (all buffers empty).
    let mut storage = provider.storage();
    assert_eq!(probe.sample(&storage).retained_bytes, 0_usize);

    // Walking a file with > COMMENTS_RETAIN_CAP comments grows buffers during the walk and shrinks
    // them back to <= COMMENTS_RETAIN_CAP upon completion.
    let many_comments = "- item: 1 # comment\n".repeat(COMMENTS_RETAIN_CAP.saturating_mul(2_usize));
    let mut consumer = CommentQueryConsumer { count: 0_usize };
    let status = YamlProbeSession::from((&provider, &mut consumer, &mut storage)).open_tree(
        NameText::from("many.yaml"),
        ByteSlice::from(many_comments.as_bytes()),
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert!(consumer.count > COMMENTS_RETAIN_CAP);
    let after_many = probe.sample(&storage).retained_bytes;
    assert!(after_many > 0_usize && after_many <= cap_bytes);
    assert!(storage.comments.capacity() <= COMMENTS_RETAIN_CAP);
    assert!(storage.parser.retained_capacity() <= YamlStorage::retained_elements_cap());

    // Parsing a large file exceeding RETAIN_NODE_CAP shrinks flat nodes and scanner stacks back to cap.
    let unit = "- item: 1 # oversized line\n";
    let reps = RETAIN_NODE_CAP / 3_usize;
    let huge = unit.repeat(reps);
    let mut huge_consumer = CommentQueryConsumer { count: 0_usize };
    let huge_status = YamlProbeSession::from((&provider, &mut huge_consumer, &mut storage))
        .open_tree(
            NameText::from("huge.yaml"),
            ByteSlice::from(huge.as_bytes()),
        );
    assert_eq!(huge_status, Ok(SyntaxAcceptance::Accepted));
    assert!(storage.parser.retained_capacity() <= YamlStorage::retained_elements_cap());
    assert!(probe.sample(&storage).retained_bytes <= cap_bytes);
}

#[test]
fn token_queries_and_mask_match_without_whole_file_cache() {
    use super::passes::tokens::{
        TokenView, direct_tokens, file_tokens, span_tokens, token_kind_mask,
    };
    use super::types::{SourceText, YamlNode};
    use crate::domain::syntax::types::{self as syntax_types, Kind};
    use crate::domain::tokens::types::Token;
    use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
    use ryo_language::{Flag, Offset};
    use ryo_parser::{ParserSessionServicePort as _, ParserSource};
    use ryo_parser_yaml::{YamlParser, YamlSession};

    let yaml = "---\n# lead\na: &anc [1, 2]\nb: *anc\nc: \"hi\"\nd: 'lo'\ne: |\n  body\nf: >\n  fold\n? k\n: v\n...\n";
    let mut storage = YamlStorage::empty();
    {
        let mut session = YamlSession::from((&YamlParser, &mut storage));
        let _parsed = session
            .parse(ParserSource::from(yaml))
            .expect("fixture parses");
    }
    let view = storage.view();
    let mask = token_kind_mask(view.present_tokens);
    let token_view = TokenView {
        nodes: view.tree.as_slice(),
        node_flags: view.node_flags,
        comments: view.comment_spans,
        source: SourceText(yaml),
        present: view.present_tokens,
    };

    let mut all_tokens = Vec::new();
    file_tokens(token_view, TokenSelection::All, &mut all_tokens);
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

    // Comment-only selection returns only comments with zero AST scan.
    let comment_bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
    let mut comment_only_mask = KindMask::EMPTY;
    comment_only_mask.extend([comment_bits]);
    let mut only_comments = Vec::new();
    file_tokens(
        token_view,
        TokenSelection::Only(comment_only_mask),
        &mut only_comments,
    );
    assert_eq!(only_comments.len(), 1_usize);
    assert_eq!(only_comments[0].kind, comment_bits);

    // span_tokens over the flow sequence slice finds `[`, `,`, `]`.
    let seq_start = yaml.find('[').expect("bracket offset");
    let seq_end = yaml.find(']').expect("close bracket offset") + 1_usize;
    let mut seq_toks = Vec::new();
    span_tokens(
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

    // direct_tokens on the root stream finds zero significant tokens.
    let mut root_sig = Vec::new();
    direct_tokens(
        token_view,
        YamlNode(0_u32),
        TokenSelection::SignificantOnly,
        &mut root_sig,
    );
    assert_eq!(root_sig.len(), 0_usize);
}
