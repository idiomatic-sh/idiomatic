//! Unit tests verifying YAML 1.2 AST lowering, lexical tokens, numeric facts, and expression keys.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::adapters::ts_yaml::factory as ts_yaml_factory;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeList, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

#[derive(Default)]
struct TreeInspectConsumer {
    doc_spans: Vec<(u32, u32)>,
    doc_has_start: Vec<bool>,
    doc_has_end: Vec<bool>,
    flow_map_bare_nodes: usize,
    flow_pairs: Vec<(u32, u32)>,
    block_pairs: Vec<(u32, u32)>,
    colon_spans: Vec<(u32, u32)>,
    question_spans: Vec<(u32, u32)>,
    dash_spans: Vec<(u32, u32)>,
    comma_spans: Vec<(u32, u32)>,
    escape_count: usize,
    yaml_versions: Vec<String>,
    expr_keys: Vec<String>,
}

struct TreeInspectWalk<'a, T>(&'a mut TreeInspectConsumer, &'a T);

impl<'a, T> From<(&'a mut TreeInspectConsumer, &'a T)> for TreeInspectWalk<'a, T> {
    fn from((consumer, tree): (&'a mut TreeInspectConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for TreeInspectConsumer {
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
        = TreeInspectWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for TreeInspectWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let doc_k = syntax_types::kind_bits(Kind::Node(Node::Document));
        let flow_map_k = syntax_types::kind_bits(Kind::Node(Node::FlowMapping));
        let flow_val_k = syntax_types::kind_bits(Kind::Node(Node::FlowValue));
        let flow_pair_k = syntax_types::kind_bits(Kind::Node(Node::FlowPair));
        let block_pair_k = syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair));
        let esc_k = syntax_types::kind_bits(Kind::Node(Node::EscapeSequence));
        let ver_k = syntax_types::kind_bits(Kind::Node(Node::YamlVersion));
        let doc_start_t = syntax_types::kind_bits(Kind::Token(Token::DocStart));
        let doc_end_t = syntax_types::kind_bits(Kind::Token(Token::DocEnd));
        let colon_t = syntax_types::kind_bits(Kind::Token(Token::Colon));
        let question_t = syntax_types::kind_bits(Kind::Token(Token::Question));
        let dash_t = syntax_types::kind_bits(Kind::Token(Token::Dash));
        let comma_t = syntax_types::kind_bits(Kind::Token(Token::Comma));

        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        let mut toks = SyntaxTokenList(Vec::new());
        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind == doc_k {
                self.0
                    .doc_spans
                    .push((u32::from(facts.span.start), u32::from(facts.span.end)));
                toks.0.clear();
                self.1.tokens(node, TokenSelection::All, &mut toks);
                self.0
                    .doc_has_start
                    .push(toks.0.iter().any(|tok| tok.kind == doc_start_t));
                self.0
                    .doc_has_end
                    .push(toks.0.iter().any(|tok| tok.kind == doc_end_t));
                if let SyntaxValue::Expression(expr) =
                    self.1.fact(node, SyntaxProperty::ExpressionKey)?
                {
                    self.0.expr_keys.push(expr.shape.to_string());
                }
            } else if facts.kind == flow_map_k {
                kids.0.clear();
                self.1.children(node, &mut kids);
                for &child in &kids.0 {
                    if self.1.node_kind(child) == flow_val_k {
                        self.0.flow_map_bare_nodes += 1_usize;
                    }
                }
            } else if facts.kind == flow_pair_k {
                self.0
                    .flow_pairs
                    .push((u32::from(facts.span.start), u32::from(facts.span.end)));
            } else if facts.kind == block_pair_k {
                self.0
                    .block_pairs
                    .push((u32::from(facts.span.start), u32::from(facts.span.end)));
            } else if facts.kind == esc_k {
                self.0.escape_count += 1_usize;
            } else if facts.kind == ver_k
                && let SyntaxValue::Text(ver) = self.1.fact(node, SyntaxProperty::StaticName)?
            {
                self.0.yaml_versions.push(ver.to_string());
            } else {
                // Other AST nodes do not record extra summary metadata.
            }

            toks.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            for tok in &toks.0 {
                let pair = (u32::from(tok.span.start), u32::from(tok.span.end));
                if tok.kind == colon_t {
                    self.0.colon_spans.push(pair);
                } else if tok.kind == question_t {
                    self.0.question_spans.push(pair);
                } else if tok.kind == dash_t {
                    self.0.dash_spans.push(pair);
                } else if tok.kind == comma_t {
                    self.0.comma_spans.push(pair);
                } else {
                    // Other tokens are not tracked in this summary.
                }
            }

            kids.0.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.0.iter().rev().copied());
        }
        Ok(())
    }
}

fn open_for_inspect<P: SyntaxTreeOutboundPort>(adapter: &P, yaml: &str) -> TreeInspectConsumer {
    let mut storage = adapter.storage();
    let mut consumer = TreeInspectConsumer::default();
    let status = {
        let mut session = P::Session::from((
            adapter,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        session.open_tree(
            NameText::from("case.yaml"),
            ByteSlice::from(yaml.as_bytes()),
        )
    };
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted), "yaml:\n{yaml}");
    consumer
}

fn inspect_yaml(yaml: &str) -> TreeInspectConsumer {
    let adapter = ts_yaml_factory::new(QuietKit);
    open_for_inspect(&adapter, yaml)
}

#[test]
fn multi_document_markers_and_eof_block_spans_match_yamllint() {
    let single = inspect_yaml("---\na: 1\n");
    assert_eq!(single.doc_spans, vec![(0, 9)]);
    assert_eq!(single.doc_has_start, vec![true]);
    assert_eq!(single.doc_has_end, vec![false]);

    let multi = inspect_yaml("%YAML 1.2\n---\na: 1\n---\nb: 2\n...\n");
    assert_eq!(multi.doc_spans, vec![(0, 18), (19, 31)]);
    assert_eq!(multi.doc_has_start, vec![true, true]);
    assert_eq!(multi.doc_has_end, vec![false, true]);
}

#[test]
fn flow_mapping_lone_nodes_escapes_and_direct_tokens_match_spec() {
    let res = inspect_yaml(
        "a: {{template_key}}\nb: [1, 2,]\nc: \"hi\\n\"\nd: 'it''s'\n? k\n: v\ne:\n  - x\n",
    );
    assert_eq!(res.flow_map_bare_nodes, 2_usize);
    assert_eq!(res.escape_count, 2_usize);
    assert_eq!(res.comma_spans.len(), 2_usize);
    assert_eq!(res.question_spans.len(), 1_usize);
    assert_eq!(res.colon_spans.len(), 6_usize);
    assert_eq!(res.dash_spans.len(), 1_usize);
}
