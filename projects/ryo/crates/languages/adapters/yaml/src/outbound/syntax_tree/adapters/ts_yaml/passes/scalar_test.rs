//! Unit and regression tests for YAML 1.2 plain scalar folding and reentrant `with_fact_bytes`.

use super::super::super::factory as ts_yaml_factory;
use super::super::super::schemas;
use super::super::super::types::{ScalarText, SourceText};
use super::super::facts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_parser::{ParserSessionServicePort as _, ParserSource};
use ryo_parser_yaml::{YamlParser, YamlSession};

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
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(NameText::from(file), ByteSlice::from(yaml))
}

#[test]
fn single_line_plain_scalar_borrows_without_allocating() {
    let yaml = "key: hello\n";
    let mut storage = schemas::new_storage();
    {
        let mut session = YamlSession::from((&YamlParser, &mut storage.parser));
        let _parsed = session.parse(ParserSource::from(yaml)).expect("parse yaml");
    }
    let parsed = storage.parser.view();
    let pos = u32::try_from(yaml.find("hello").expect("hello offset")).expect("u32");
    let end = pos + u32::try_from("hello".len()).expect("u32");
    let idx = parsed
        .tree
        .as_slice()
        .iter()
        .enumerate()
        .rev()
        .find(|(_, flat)| u32::from(flat.start()) == pos && u32::from(flat.end()) == end)
        .map(|(i, _)| u32::try_from(i).expect("u32"))
        .expect("plain scalar node");
    let decoded = facts::decode_scalar(
        parsed.tree.as_slice(),
        parsed.node_flag_bits,
        parsed.block_scalars,
        idx,
        SourceText(yaml),
    )
    .expect("decode plain");
    assert!(
        matches!(decoded, ScalarText::Borrowed("hello")),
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

impl TreeConsumerServicePort for PlainConsumer {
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
        let val_field = ryo_language::FieldCode::from(crate::domain::fields::types::Field::Value);
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == pair_kind {
                let mut vals = Vec::new();
                self.1.field_children(node, val_field, &mut vals);
                let val = vals[0];
                let SyntaxValue::Text(fact_text) =
                    self.1.fact(val, SyntaxProperty::StringDecoded)?
                else {
                    panic!("expected StringDecoded text");
                };
                let FactBytesMatch::Found(bytes_text) =
                    self.1
                        .with_fact_bytes(val, SyntaxProperty::StringDecoded, |bytes| {
                            str::from_utf8(bytes).expect("utf8").to_owned()
                        })?
                else {
                    panic!("expected with_fact_bytes Found");
                };
                assert_eq!(fact_text.as_str(), bytes_text.as_str());
                let FactBytesMatch::Found(static_text) =
                    self.1
                        .with_fact_bytes(val, SyntaxProperty::StaticName, |bytes| {
                            str::from_utf8(bytes).expect("utf8").to_owned()
                        })?
                else {
                    panic!("expected StaticName Found");
                };
                assert_eq!(fact_text.as_str(), static_text.as_str());
                self.0.decoded.push(bytes_text);
            }
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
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
        super::fold_plain_scalar("hello   \n\t  world  \n  \n  again"),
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
        let val_field = ryo_language::FieldCode::from(crate::domain::fields::types::Field::Value);
        let mut pairs = Vec::new();
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == pair_kind {
                pairs.push(node);
            }
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
        }
        assert_eq!(pairs.len(), 4_usize);
        let mut vals = Vec::new();
        for &pair in &pairs {
            let mut field_vals = Vec::new();
            self.1.field_children(pair, val_field, &mut field_vals);
            vals.push(field_vals[0]);
        }

        let mut results = Vec::new();
        let outer = self
            .1
            .with_fact_bytes(vals[0], SyntaxProperty::StringDecoded, |b0| {
                results.push(str::from_utf8(b0).expect("utf8").to_owned());
                let _r1 = self
                    .1
                    .with_fact_bytes(vals[1], SyntaxProperty::StringDecoded, |b1| {
                        results.push(str::from_utf8(b1).expect("utf8").to_owned());
                        let _r2 = self
                            .1
                            .with_fact_bytes(vals[2], SyntaxProperty::StringDecoded, |b2| {
                                results.push(str::from_utf8(b2).expect("utf8").to_owned());
                                let _r3 = self
                                    .1
                                    .with_fact_bytes(vals[3], SyntaxProperty::StringDecoded, |b3| {
                                        results.push(str::from_utf8(b3).expect("utf8").to_owned());
                                    })
                                    .expect("reentrant multiline plain");
                            })
                            .expect("reentrant block scalar");
                    })
                    .expect("reentrant single quoted");
            })?;
        assert!(matches!(outer, FactBytesMatch::Found(())));

        let ptr_outer = self
            .1
            .with_fact_bytes(pairs[0], SyntaxProperty::QualifiedName, |p0| {
                results.push(str::from_utf8(p0).expect("utf8").to_owned());
                let _p1 = self
                    .1
                    .with_fact_bytes(pairs[1], SyntaxProperty::QualifiedName, |p1| {
                        results.push(str::from_utf8(p1).expect("utf8").to_owned());
                    })
                    .expect("reentrant QualifiedName");
            })?;
        assert!(matches!(ptr_outer, FactBytesMatch::Found(())));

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
