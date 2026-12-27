//! Contract and unit proofs for `SyntaxTreeSwcHtmlTreeAdapter`.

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
fn tokens_stay_lazy_for_mask_queries_and_trim_after_walk() {
    use super::constants::RETAIN_TOKEN_CAP;
    use crate::domain::syntax::types::{self as syntax_types, Kind};
    use crate::domain::tokens::types::Token;
    use ryo_language::Flag;
    use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSelection};

    struct TokenProbe {
        materialize: bool,
        saw_start_tag: Flag,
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
            self.0.saw_start_tag = self.1.has_token_kind(start_tag);
            if self.0.materialize {
                let mut kids = Vec::new();
                self.1.children(self.1.root(), &mut kids);
                let mut toks: Vec<SyntaxToken> = Vec::new();
                for kid in kids {
                    self.1.tokens(kid, TokenSelection::All, &mut toks);
                }
                self.0.tok_count = toks.len();
            }
            Ok(())
        }
    }

    let mut large_html = String::from("<html><body>");
    for _ in 0_usize..2_500_usize {
        large_html.push_str("<div>x</div>");
    }
    large_html.push_str("</body></html>");

    let adapter = super::adapter::SyntaxTreeSwcHtmlTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();

    let mut mask_only = TokenProbe {
        materialize: false,
        saw_start_tag: Flag::Lowered,
        tok_count: 0_usize,
    };
    {
        let mut session =
            super::adapter::HtmlTreeSessionService::from((&adapter, &mut mask_only, &mut storage));
        assert_eq!(
            session.open_tree(
                NameText::from("page.html"),
                ByteSlice::from(large_html.as_bytes()),
            ),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    assert_eq!(mask_only.saw_start_tag, Flag::Raised);
    assert_eq!(
        storage.tokens.spans.capacity(),
        0_usize,
        "has_token_kind must not materialize full token buffer"
    );

    let mut materialized = TokenProbe {
        materialize: true,
        saw_start_tag: Flag::Lowered,
        tok_count: 0_usize,
    };
    {
        let mut session = super::adapter::HtmlTreeSessionService::from((
            &adapter,
            &mut materialized,
            &mut storage,
        ));
        assert_eq!(
            session.open_tree(
                NameText::from("page.html"),
                ByteSlice::from(large_html.as_bytes()),
            ),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    assert_eq!(materialized.saw_start_tag, Flag::Raised);
    assert!(materialized.tok_count > 0_usize);
    assert_eq!(storage.tokens.spans.len(), 0_usize);
    assert!(storage.tokens.spans.capacity() <= RETAIN_TOKEN_CAP);
    assert!(storage.tokens.meta.capacity() <= RETAIN_TOKEN_CAP);
}

struct BindingAudit {
    decls_seen: usize,
    refs_seen: usize,
    ref_writes: Option<i64>,
    ref_reads: Option<i64>,
    ref_state: Option<ryo_language::walk::concepts::syntax_stream::schema::BindingState>,
    ref_target_tag: Option<String>,
    ref_ancestor_count: usize,
}

struct AuditWalk<'a, T>(&'a mut BindingAudit, &'a T);

impl<'a, T> From<(&'a mut BindingAudit, &'a T)> for AuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut BindingAudit, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for BindingAudit {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = AuditWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for AuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        use crate::domain::nodes::types::Node;
        use crate::domain::syntax::types::{self as syntax_types, Kind};
        use ryo_language::SyntaxProperty;
        use ryo_language::walk::concepts::syntax_stream::schema::{
            BindingAccess, BindingState, SyntaxValue,
        };
        use ryo_language::walk::concepts::syntax_tree::schema::{NodeLookup, SemanticEdge};

        let attr_kind = syntax_types::kind_bits(Kind::Node(Node::Attribute));
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == attr_kind {
                let access = self.1.fact(node, SyntaxProperty::BindingAccess)?;
                match access {
                    SyntaxValue::BindingAccess(BindingAccess::Declaration) => {
                        self.0.decls_seen += 1_usize;
                        assert_eq!(
                            self.1.fact(node, SyntaxProperty::BindingState)?,
                            SyntaxValue::BindingState(BindingState::AlternativeDeclarations)
                        );
                    }
                    SyntaxValue::BindingAccess(BindingAccess::Read) => {
                        self.0.refs_seen += 1_usize;
                        if let SyntaxValue::Number(writes) =
                            self.1.fact(node, SyntaxProperty::BindingWrites)?
                        {
                            self.0.ref_writes = Some(i64::from(writes));
                        }
                        if let SyntaxValue::Number(reads) =
                            self.1.fact(node, SyntaxProperty::BindingReads)?
                        {
                            self.0.ref_reads = Some(i64::from(reads));
                        }
                        if let SyntaxValue::BindingState(state) =
                            self.1.fact(node, SyntaxProperty::BindingState)?
                        {
                            self.0.ref_state = Some(state);
                        }
                        let mut ancestors = Vec::new();
                        if let NodeLookup::Found(target) = self.1.semantic_edge_with_ancestors(
                            node,
                            SemanticEdge::Declaration,
                            &mut ancestors,
                        ) {
                            if let SyntaxValue::Text(tag) =
                                self.1.fact(target, SyntaxProperty::StaticName)?
                            {
                                self.0.ref_target_tag = Some(tag.to_string());
                            }
                            self.0.ref_ancestor_count = ancestors.len();
                        }
                    }
                    SyntaxValue::Absent
                    | SyntaxValue::BindingAccess(
                        BindingAccess::Write | BindingAccess::ReadWrite | BindingAccess::Type,
                    )
                    | SyntaxValue::Text(_)
                    | SyntaxValue::Number(_)
                    | SyntaxValue::PatternStatus(_)
                    | SyntaxValue::BindingState(_)
                    | SyntaxValue::Expression(_)
                    | SyntaxValue::FloatOrder { .. }
                    | SyntaxValue::Items(_) => {}
                }
            }
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
        }
        Ok(())
    }
}

#[test]
fn formatting_element_reconstruction_duplicate_spans_preserve_bindings_without_panicking() {
    use ryo_language::walk::concepts::syntax_stream::schema::BindingState;

    let html = b"<p><b id=x>one</p>two</b><label for=x>lbl</label>";
    let adapter = super::adapter::SyntaxTreeSwcHtmlTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let mut audit = BindingAudit {
        decls_seen: 0_usize,
        refs_seen: 0_usize,
        ref_writes: None,
        ref_reads: None,
        ref_state: None,
        ref_target_tag: None,
        ref_ancestor_count: 0_usize,
    };
    let mut session =
        super::adapter::HtmlTreeSessionService::from((&adapter, &mut audit, &mut storage));
    assert_eq!(
        session.open_tree(
            NameText::from("adopt.html"),
            ByteSlice::from(html.as_slice())
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(audit.decls_seen, 2_usize);
    assert_eq!(audit.refs_seen, 1_usize);
    assert_eq!(audit.ref_writes, Some(2_i64));
    assert_eq!(audit.ref_reads, Some(1_i64));
    assert_eq!(audit.ref_state, Some(BindingState::AlternativeDeclarations));
    assert_eq!(audit.ref_target_tag.as_deref(), Some("b"));
    assert!(audit.ref_ancestor_count >= 4_usize);
}

#[test]
fn deep_nested_ids_use_linear_parent_linked_ancestor_table() {
    use super::passes::{bindings, tokens};
    use super::types::{HtmlInner, SourceText};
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

    // Run `swc_html_parser::parse_document` on a 16 MiB thread stack (in debug builds SWC's parser
    // recurses on 5,000 nested tags), then verify `collect_id_bindings` & `collect_decl_ancestors`
    // run iteratively in O(D) memory.
    let handle = std::thread::Builder::new()
        .name(String::from("html-deep-5000"))
        .stack_size(16_usize * 1_024_usize * 1_024_usize)
        .spawn(move || {
            let (parsed, _errs) = tokens::parse_document(SourceText(&html));
            let mut doc = parsed.expect("parse deep html");
            {
                let table = bindings::collect_id_bindings(&doc, Offset::from(0_u32));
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
                assert!(matches!(ancestors[0].inner, HtmlInner::Document(_)));
                assert!(
                    matches!(ancestors[1].inner, HtmlInner::Element(el) if el.tag_name.as_ref() == "html")
                );
                assert!(
                    matches!(ancestors[2].inner, HtmlInner::Element(el) if el.tag_name.as_ref() == "body")
                );
                assert!(matches!(
                    ancestors[DEPTH + 1_usize].inner,
                    HtmlInner::Element(el) if el.tag_name.as_ref() == "div"
                ));
            }
            // Iteratively dismantle the 5,000-deep `swc_html_ast::Document` before drop
            // so `swc_html_ast`'s derived recursive `Drop` does not overflow the stack.
            let mut pending = core::mem::take(&mut doc.children);
            while let Some(child) = pending.pop() {
                if let swc_html_ast::Child::Element(mut elem) = child {
                    pending.append(&mut elem.children);
                    if let Some(mut frag) = elem.content.take() {
                        pending.append(&mut frag.children);
                    }
                }
            }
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
    let adapter = super::adapter::SyntaxTreeSwcHtmlTreeAdapter::new(QuietKit);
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
