//! Unit and regression tests for YAML 1.2 plain scalar folding and reentrant `with_fact_bytes`.

use super::super::super::factory as ts_yaml_factory;
use super::super::super::schemas;
use super::super::super::types::{NodeFlagBits, ScalarText, SourceText, YamlNode, YamlSlice};
use super::super::scalar;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, SyntaxFactBytesView};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, FieldCode, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_parser::tree::types::ParserSource;

fn open_with_storage<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    yaml: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(NameText::from(file), ByteSlice::from(yaml))
}

#[test]
fn single_line_plain_scalar_borrows_without_allocating() {
    let yaml = "key: hello\n";
    let mut storage = schemas::new_storage();
    let _parsed = storage
        .parser
        .parse(ParserSource::from(yaml))
        .expect("parse yaml");
    let parsed = storage.parser.view();
    let pos = u32::try_from(yaml.find("hello").expect("hello offset")).expect("u32");
    let end = pos + u32::try_from("hello".len()).expect("u32");
    let idx = parsed
        .tree
        .nodes
        .iter()
        .enumerate()
        .rev()
        .find(|(_, flat)| u32::from(flat.start) == pos && u32::from(flat.end) == end)
        .map(|(i, _)| u32::try_from(i).expect("u32"))
        .expect("plain scalar node");
    let decoded = scalar::decode_scalar(
        parsed.tree.nodes,
        NodeFlagBits(parsed.node_flag_bits),
        parsed.block_scalars,
        YamlNode(idx),
        SourceText(yaml),
    )
    .expect("decode plain");
    assert!(
        matches!(decoded, ScalarText::Borrowed(YamlSlice("hello"))),
        "single-line plain scalar must borrow directly without allocation, got {decoded:?}"
    );
}

#[derive(Default)]
struct PlainConsumer {
    decoded: Vec<String>,
}

struct PlainWalk<'a, T>(&'a mut PlainConsumer, &'a T);

impl<'a, T> From<(&'a mut PlainConsumer, &'a T)> for PlainWalk<'a, T> {
    fn from((consumer, tree): (&'a mut PlainConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for PlainConsumer {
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
        = PlainWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for PlainWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let pair_kind = syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair));
        let val_field = FieldCode::from(Field::Value);
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == pair_kind {
                let mut vals = NodeList(Vec::new());
                self.1.field_children(node, val_field, &mut vals);
                let val = vals.0[0];
                let SyntaxValue::Text(fact_text) =
                    self.1.fact(val, SyntaxProperty::StringDecoded)?
                else {
                    panic!("expected StringDecoded text");
                };
                let decoded_fact = self.1.fact_bytes(val, SyntaxProperty::StringDecoded)?;
                let SyntaxFactBytesView::Bytes(decoded_bytes) =
                    SyntaxFactBytesView::from(&decoded_fact)
                else {
                    panic!("expected fact_bytes Bytes");
                };
                let bytes_text = str::from_utf8(<&[u8]>::from(decoded_bytes))
                    .expect("utf8")
                    .to_owned();
                assert_eq!(fact_text.as_str(), bytes_text.as_str());
                let static_fact = self.1.fact_bytes(val, SyntaxProperty::StaticName)?;
                let SyntaxFactBytesView::Bytes(static_bytes) =
                    SyntaxFactBytesView::from(&static_fact)
                else {
                    panic!("expected StaticName Bytes");
                };
                let static_text = str::from_utf8(<&[u8]>::from(static_bytes))
                    .expect("utf8")
                    .to_owned();
                assert_eq!(fact_text.as_str(), static_text.as_str());
                self.0.decoded.push(bytes_text);
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.0.iter().rev().copied());
        }
        Ok(())
    }
}

#[test]
fn multiline_plain_scalars_fold_per_yaml_1_2_spec() {
    let adapter = ts_yaml_factory::new(QuietKit);
    let mut storage = adapter.storage();
    let cases = [
        ("key: hello\n", "hello"),
        ("key: hello\n  world\n", "hello world"),
        ("key: hello\n\n  world\n", "hello\nworld"),
        ("key: hello\n  world\n\n  again\n", "hello world\nagain"),
        ("key: hello\n\n\n  world\n", "hello\n\nworld"),
        (
            "key: hello   \n  \tworld  \n  \n  again\n",
            "hello world\nagain",
        ),
        (
            "key: hello\r\n  world\r\n\r\n  again\r\n",
            "hello world\nagain",
        ),
    ];

    for (yaml, expected) in cases {
        let mut consumer = PlainConsumer::default();
        let status = open_with_storage(
            &adapter,
            &mut consumer,
            &mut storage,
            "plain.yaml",
            yaml.as_bytes(),
        );
        assert_eq!(status, Ok(SyntaxAcceptance::Accepted), "yaml:\n{yaml}");
        assert_eq!(
            consumer.decoded,
            vec![expected.to_owned()],
            "folded mismatch for yaml:\n{yaml}"
        );
    }
    assert_eq!(
        super::fold_plain_scalar(YamlSlice("hello   \n\t  world  \n  \n  again")).0,
        "hello world\nagain"
    );
}

#[derive(Default)]
struct ReentrantConsumer {
    observed: Vec<String>,
}

struct ReentrantWalk<'a, T>(&'a mut ReentrantConsumer, &'a T);

impl<'a, T> From<(&'a mut ReentrantConsumer, &'a T)> for ReentrantWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ReentrantConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ReentrantConsumer {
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
        = ReentrantWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ReentrantWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let pair_kind = syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair));
        let val_field = FieldCode::from(Field::Value);
        let mut pairs = Vec::new();
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == pair_kind {
                pairs.push(node);
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.0.iter().rev().copied());
        }
        assert_eq!(pairs.len(), 4_usize);
        let mut vals = Vec::new();
        for &pair in &pairs {
            let mut field_vals = NodeList(Vec::new());
            self.1.field_children(pair, val_field, &mut field_vals);
            vals.push(field_vals.0[0]);
        }

        let mut results = Vec::new();
        for node in [vals[0], vals[1], vals[2], vals[3]] {
            let fact = self.1.fact_bytes(node, SyntaxProperty::StringDecoded)?;
            let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&fact) else {
                panic!("expected StringDecoded fact_bytes");
            };
            results.push(
                str::from_utf8(<&[u8]>::from(bytes))
                    .expect("utf8")
                    .to_owned(),
            );
        }
        for pair in [pairs[0], pairs[1]] {
            let fact = self.1.fact_bytes(pair, SyntaxProperty::QualifiedName)?;
            let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&fact) else {
                panic!("expected QualifiedName fact_bytes");
            };
            results.push(
                str::from_utf8(<&[u8]>::from(bytes))
                    .expect("utf8")
                    .to_owned(),
            );
        }

        self.0.observed = results;
        Ok(())
    }
}

#[test]
fn with_fact_bytes_allows_reentrant_calls_on_escaped_block_plain_and_pointers() {
    let adapter = ts_yaml_factory::new(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = ReentrantConsumer::default();
    let yaml = concat!(
        "dq: \"hello\\nworld\"\n",
        "sq: 'it''s'\n",
        "blk: >-\n",
        "  alpha\n",
        "  beta\n",
        "plain: foo\n",
        "  bar\n",
    );
    let status = open_with_storage(
        &adapter,
        &mut consumer,
        &mut storage,
        "reentrant.yaml",
        yaml.as_bytes(),
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(
        consumer.observed,
        vec![
            "hello\nworld".to_owned(),
            "it's".to_owned(),
            "alpha beta".to_owned(),
            "foo bar".to_owned(),
            "/dq".to_owned(),
            "/sq".to_owned(),
        ]
    );
}
