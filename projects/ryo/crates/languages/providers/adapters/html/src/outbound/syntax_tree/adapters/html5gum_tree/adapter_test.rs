//! Contract and unit proofs for `SyntaxTreeHtml5GumTreeAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};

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

impl TreeConsumerServicePort for NoopConsumer {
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
        let mut session = P::Session::from((adapter, &mut consumer, &mut storage));
        session.open_tree(file, source)?
    };
    if status == SyntaxAcceptance::Accepted {
        assert_eq!(consumer.visited, 1_usize);
    }
    Ok(status)
}

type Input = (&'static str, &'static [u8]);
type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_html_document"),
        word: Word::Succeeds,
        input: || ("page.html", b"<!doctype html><html><body></body></html>"),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || ("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_invalid_utf8_html"),
        word: Word::Refuses,
        input: || ("bad.html", &[0xff_u8, 0xfe_u8]),
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn subject((file, source): Input) -> Result<Value, Failure> {
    let adapter = super::factory::new(QuietKit);
    open_outbound(&adapter, NameText::from(file), ByteSlice::from(source))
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

#[test]
fn capabilities_keep_normalized_static_names() {
    use ryo_language::walk::concepts::syntax_tree_provider::interface::{
        RawNameNormalization, SyntaxTreeProviderServicePort as _,
    };

    let provider = crate::factory::new(QuietKit);
    assert_eq!(
        provider.capabilities().static_name_raw_bytes,
        RawNameNormalization::Normalized
    );
}

#[test]
fn single_pass_tokens_and_masks_trim_after_walk() {
    use super::constants::{RETAIN_NODE_CAP, RETAIN_TOKEN_CAP};
    use crate::domain::syntax::types::{self as syntax_types, Kind};
    use crate::domain::tokens::types::Token;
    use ryo_language::Flag;
    use ryo_language::walk::concepts::syntax_tree::schema::{
        MaskAvailability, SyntaxToken, TokenSelection,
    };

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
            let mut kids = Vec::new();
            self.1.children(self.1.root(), &mut kids);
            let mut toks: Vec<SyntaxToken> = Vec::new();
            for kid in kids {
                self.1.tokens(kid, TokenSelection::All, &mut toks);
            }
            self.0.tok_count = toks.len();
            Ok(())
        }
    }

    let mut large_html = String::from("<html><body>");
    for _ in 0_usize..2_500_usize {
        large_html.push_str("<div>x</div>");
    }
    large_html.push_str("</body></html>");

    let adapter = super::adapter::SyntaxTreeHtml5GumTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();

    let mut probe = TokenProbe {
        saw_start_tag: Flag::Lowered,
        masks_supported: Flag::Lowered,
        tok_count: 0_usize,
    };
    {
        let mut session =
            super::adapter::HtmlTreeSessionService::from((&adapter, &mut probe, &mut storage));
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

#[test]
fn deep_nested_ids_use_linear_parent_linked_ancestor_table() {
    use super::passes::{bindings, parse};
    use super::types::{ArenaNodeKind, HtmlArena, SourceText};
    use core::fmt::Write as _;
    use ryo_language::Offset;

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

    // Flat-arena parsing and binding indexing are 100% iterative O(1)-stack even on a 512 KiB stack.
    let handle = std::thread::Builder::new()
        .name(String::from("html-deep-5000"))
        .stack_size(512_usize * 1_024_usize)
        .spawn(move || {
            let mut arena = HtmlArena::new();
            let src_len = Offset::from(u32::try_from(html.len()).expect("len fits u32"));
            parse::parse_document(SourceText(&html), Offset::from(0_u32), src_len, &mut arena);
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
                arena.nodes[ancestors[0].idx.index().expect("doc")].kind,
                ArenaNodeKind::Document
            );
            assert_eq!(
                arena.nodes[ancestors[1].idx.index().expect("html")]
                    .name
                    .resolve(&html, &arena.slab),
                Ok("html")
            );
            assert_eq!(
                arena.nodes[ancestors[2].idx.index().expect("body")]
                    .name
                    .resolve(&html, &arena.slab),
                Ok("body")
            );
            assert_eq!(
                arena.nodes[ancestors[DEPTH + 1_usize].idx.index().expect("div")]
                    .name
                    .resolve(&html, &arena.slab),
                Ok("div")
            );
        })
        .expect("spawn deep html thread");
    handle.join().expect("deep html thread succeeds");
}

#[test]
fn span_tokens_uses_binary_search_over_flat_token_buffer() {
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::types::{self as syntax_types, Kind};
    use crate::domain::tokens::types::Token;
    use ryo_language::SyntaxProperty;
    use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
    use ryo_language::walk::concepts::syntax_tree::schema::{
        KindMask, SyntaxToken, TokenSelection,
    };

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
            let mut only_start = KindMask::EMPTY;
            only_start.extend([start_tag]);

            self.1
                .file_tokens(TokenSelection::All, &mut self.0.file_all);
            let mut stack = vec![self.1.root()];
            let mut kids = Vec::new();
            while let Some(node) = stack.pop() {
                if self.1.node_kind(node) == elem_kind
                    && self.1.fact(node, SyntaxProperty::StaticName)?
                        == SyntaxValue::Text("div".into())
                {
                    let span = self.1.node(node).span;
                    self.1
                        .span_tokens(node, span, TokenSelection::All, &mut self.0.div_all);
                    self.1.span_tokens(
                        node,
                        span,
                        TokenSelection::SignificantOnly,
                        &mut self.0.div_sig,
                    );
                    self.1.span_tokens(
                        node,
                        span,
                        TokenSelection::Only(only_start),
                        &mut self.0.div_tags,
                    );
                }
                kids.clear();
                self.1.children(node, &mut kids);
                stack.extend(kids.iter().rev().copied());
            }
            Ok(())
        }
    }

    let html = b"<!doctype html><html><body><div><!-- c --><p>hi</p><span>ok</span></div><p>after</p></body></html>";
    let adapter = super::adapter::SyntaxTreeHtml5GumTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let mut audit = SpanTokenAudit {
        div_all: Vec::new(),
        div_sig: Vec::new(),
        div_tags: Vec::new(),
        file_all: Vec::new(),
    };
    let mut session =
        super::adapter::HtmlTreeSessionService::from((&adapter, &mut audit, &mut storage));
    assert_eq!(
        session.open_tree(
            NameText::from("tokens.html"),
            ByteSlice::from(html.as_slice())
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(audit.file_all.len() > audit.div_all.len());
    // `<div>`, `<!-- c -->`, `<p>`, `hi`, `</p>`, `<span>`, `ok`, `</span>`, `</div>` = 9 tokens
    assert_eq!(audit.div_all.len(), 9_usize);
    // Excluding `<!-- c -->` trivia comment = 8 significant tokens
    assert_eq!(audit.div_sig.len(), 8_usize);
    // Start tags inside div: `<div>`, `<p>`, `<span>` = 3
    assert_eq!(audit.div_tags.len(), 3_usize);
    for pair in audit.div_all.windows(2_usize) {
        if let [first, second] = pair {
            assert!(first.span.end <= second.span.start);
        }
    }
}
