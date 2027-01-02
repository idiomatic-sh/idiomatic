//! Contract and unit proofs for `SyntaxTreeTsYamlAdapter`.

use super::passes::pointer;
use super::schemas;
use super::types::{NodeFlagBits, PointerLookup, SourceText, TsYamlStorage, YamlNode};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::fmt::Write as _;
use ryo_language::RawNameNormalization;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeList, SyntaxFactBytesView, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort as _, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::{
    RejectingValidatorConsumer, TestFlatTreeValidator,
};
use ryo_parser::flat_tree_validator::interface_test::RejectingFlatTreeValidator;
use ryo_parser::tree::types::{FlatNode, ParserSource};
use ryo_parser_yaml::{Field, NodeKind};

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

fn parse_flat_for_test(yaml: &str) -> TsYamlStorage {
    let mut storage = schemas::new_storage();
    let _parsed = storage
        .parser
        .parse(ParserSource::from(yaml))
        .expect("parse yaml fixture");
    storage
}

fn find_node_for_span(nodes: &[FlatNode<NodeKind, Field>], start: usize, end: usize) -> YamlNode {
    let start_u32 = u32::try_from(start).expect("start u32");
    let end_u32 = u32::try_from(end).expect("end u32");
    let idx = nodes
        .iter()
        .enumerate()
        .rev()
        .find(|(_, flat)| u32::from(flat.start) == start_u32 && u32::from(flat.end) == end_u32)
        .map(|(idx, _)| u32::try_from(idx).expect("idx u32"))
        .expect("node matching exact byte span");
    YamlNode(idx)
}

#[derive(Default)]
struct FactBytesConsumer {
    ancestors_entered: usize,
    pairs_seen: Vec<(String, String)>,
    colon_present: bool,
    comment_bodies: Vec<String>,
}

struct FactBytesVisitor<'a, T> {
    tree: &'a T,
    out: &'a mut FactBytesConsumer,
    pair_kind: KindBits,
    mapping_kind: KindBits,
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for FactBytesVisitor<'_, T> {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if kind == self.pair_kind {
            NodeInterest::Visit
        } else if kind == self.mapping_kind {
            NodeInterest::AncestorsOnly
        } else {
            NodeInterest::DescendOnly
        }
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        self.interest(kind)
    }

    fn enter(&mut self, node: T::Node, _facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let mut name = String::new();
        let found_name = self.tree.fact_bytes(node, SyntaxProperty::StaticName)?;
        if let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&found_name)
            && let Ok(text) = str::from_utf8(<&[u8]>::from(bytes))
        {
            name.push_str(text);
        }
        let mut ptr = String::new();
        let found_ptr = self.tree.fact_bytes(node, SyntaxProperty::QualifiedName)?;
        if let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&found_ptr)
            && let Ok(text) = str::from_utf8(<&[u8]>::from(bytes))
        {
            ptr.push_str(text);
        }
        self.out.pairs_seen.push((name, ptr));
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        node: T::Node,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        self.out.ancestors_entered += 1_usize;
        let _root_ptr = self.tree.fact_bytes(node, SyntaxProperty::QualifiedName)?;
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: T::Node) {}

    fn visit_leaf(&mut self, _node: T::Node, _facts: NodeFacts) -> Result<(), WalkError> {
        Ok(())
    }
}

struct FactBytesWalk<'a, T>(&'a mut FactBytesConsumer, &'a T);
impl_tree_consumer!(FactBytesConsumer, FactBytesWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FactBytesWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = FactBytesVisitor {
            tree: self.1,
            out: self.0,
            pair_kind: syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair)),
            mapping_kind: syntax_types::kind_bits(Kind::Node(Node::BlockMapping)),
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        self.0.colon_present = self
            .1
            .has_token_kind(syntax_types::kind_bits(Kind::Token(Token::Colon)))
            == Flag::Raised;
        for comment in self.1.comments() {
            let len = u32::from(comment.body.end).saturating_sub(u32::from(comment.body.start));
            self.0.comment_bodies.push(len.to_string());
        }
        Ok(())
    }
}

fn run_fact_bytes<P>(
    adapter: &P,
    yaml: &[u8],
) -> (Result<SyntaxAcceptance, WalkError>, FactBytesConsumer)
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut consumer = FactBytesConsumer::default();
    let status = {
        let mut session = P::Session::from((
            adapter,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        session.open_tree(NameText::from("spec.yaml"), ByteSlice::from(yaml))
    };
    (status, consumer)
}

#[derive(Default)]
struct PointerAuditConsumer {
    /// Observed `(kind, static_name, qualified_name)` for all mapping pairs and string scalars.
    entries: Vec<(KindBits, String, Option<String>)>,
}

struct PointerAuditWalk<'a, T>(&'a mut PointerAuditConsumer, &'a T);
impl_tree_consumer!(PointerAuditConsumer, PointerAuditWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for PointerAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let block_pair = syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair));
        let flow_pair = syntax_types::kind_bits(Kind::Node(Node::FlowPair));
        let string_scalar = syntax_types::kind_bits(Kind::Node(Node::StringScalar));
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let kind = self.1.node_kind(node);
            if kind == block_pair || kind == flow_pair || kind == string_scalar {
                let name = match self.1.fact(node, SyntaxProperty::StaticName)? {
                    SyntaxValue::Text(text) => text.to_string(),
                    SyntaxValue::Absent => String::new(),
                    SyntaxValue::Number(_)
                    | SyntaxValue::PatternStatus(_)
                    | SyntaxValue::BindingState(_)
                    | SyntaxValue::BindingAccess(_)
                    | SyntaxValue::Expression(_)
                    | SyntaxValue::FloatOrder { .. }
                    | SyntaxValue::Items(_) => panic!("unexpected StaticName variant"),
                };
                let ptr_fact = match self.1.fact(node, SyntaxProperty::QualifiedName)? {
                    SyntaxValue::Text(text) => Some(text.to_string()),
                    SyntaxValue::Absent => None,
                    SyntaxValue::Number(_)
                    | SyntaxValue::PatternStatus(_)
                    | SyntaxValue::BindingState(_)
                    | SyntaxValue::BindingAccess(_)
                    | SyntaxValue::Expression(_)
                    | SyntaxValue::FloatOrder { .. }
                    | SyntaxValue::Items(_) => panic!("unexpected QualifiedName variant"),
                };
                let ptr_bytes = self.1.fact_bytes(node, SyntaxProperty::QualifiedName)?;
                match (&ptr_fact, SyntaxFactBytesView::from(&ptr_bytes)) {
                    (Some(expected), SyntaxFactBytesView::Bytes(actual_bytes)) => {
                        let actual = str::from_utf8(<&[u8]>::from(actual_bytes))
                            .expect("valid UTF-8 pointer");
                        assert_eq!(expected.as_str(), actual);
                    }
                    (None, SyntaxFactBytesView::Absent) => {}
                    (expected, actual) => {
                        panic!("fact/fact_bytes mismatch: {expected:?} vs {actual:?}");
                    }
                }
                self.0.entries.push((kind, name, ptr_fact));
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

struct BlockScalarReader {
    decoded: Vec<String>,
}

struct BlockScalarWalk<'a, T>(&'a mut BlockScalarReader, &'a T);
impl_tree_consumer!(BlockScalarReader, BlockScalarWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BlockScalarWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let block_kind = syntax_types::kind_bits(Kind::Node(Node::BlockScalar));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == block_kind {
                let SyntaxValue::Text(text) = self.1.fact(node, SyntaxProperty::StringDecoded)?
                else {
                    panic!("expected decoded StringDecoded text for BlockScalar");
                };
                let decoded_fact = self.1.fact_bytes(node, SyntaxProperty::StringDecoded)?;
                let SyntaxFactBytesView::Bytes(decoded_bytes) =
                    SyntaxFactBytesView::from(&decoded_fact)
                else {
                    panic!("expected fact_bytes Bytes");
                };
                let from_bytes = str::from_utf8(<&[u8]>::from(decoded_bytes))
                    .expect("utf8 decoded")
                    .to_owned();
                assert_eq!(text.as_str(), from_bytes.as_str());
                self.0.decoded.push(from_bytes);
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.0.iter().rev().copied());
        }
        Ok(())
    }
}

fn check_fact_bytes_and_enter_ancestor() {
    let adapter = super::factory::new(QuietKit);
    let yaml = b"# head\nplain: 1\n\"quoted\": 'single'\n\"a/b\":\n  \"esc\\n\": \"val\"\n";
    let (status, consumer) = run_fact_bytes(&adapter, yaml);
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(consumer.ancestors_entered, 2_usize);
    assert!(consumer.colon_present);
    assert_eq!(consumer.comment_bodies, vec!["5"]);
    assert_eq!(
        consumer.pairs_seen,
        vec![
            ("plain".to_owned(), "/plain".to_owned()),
            ("quoted".to_owned(), "/quoted".to_owned()),
            ("a/b".to_owned(), "/a~1b".to_owned()),
            ("esc\n".to_owned(), "/a~1b/esc\n".to_owned()),
        ]
    );
}

fn check_pointer_table_sequences_escaping() {
    let adapter = super::factory::new(QuietKit);
    let yaml = b"%YAML 1.2\n---\nitems:\n  - &a0 name: first\n  - !!map name: second\n\"t~0/1\": [\"x\", {k: v}]\n";
    let (status, consumer) = run_fact_bytes(&adapter, yaml);
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(
        consumer.pairs_seen,
        vec![
            ("items".to_owned(), "/items".to_owned()),
            ("name".to_owned(), "/items/0/name".to_owned()),
            ("name".to_owned(), "/items/1/name".to_owned()),
            ("t~0/1".to_owned(), "/t~00~11".to_owned()),
        ]
    );
}

fn check_complex_yaml_keys() {
    let adapter = super::factory::new(QuietKit);
    let yaml = concat!(
        "? [a, b]\n",
        ":\n",
        "  nested: bad_val\n",
        "\"\":\n",
        "  nested: empty_val\n",
        "ok: good_val\n",
    );
    let mut storage = adapter.storage();
    let mut consumer = PointerAuditConsumer::default();
    let status = open_with_storage(
        &adapter,
        &mut consumer,
        &mut storage,
        "complex.yaml",
        yaml.as_bytes(),
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));

    let block_pair = syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair));
    let string_scalar = syntax_types::kind_bits(Kind::Node(Node::StringScalar));

    let complex_nested_pair = consumer
        .entries
        .iter()
        .filter(|(kind, name, _)| *kind == block_pair && name == "nested")
        .collect::<Vec<_>>();
    assert_eq!(complex_nested_pair.len(), 2_usize);
    assert_eq!(complex_nested_pair[0].2, None);
    assert_eq!(complex_nested_pair[1].2.as_deref(), Some("//nested"));

    let bad_val = consumer
        .entries
        .iter()
        .find(|(kind, name, _)| *kind == string_scalar && name == "bad_val")
        .expect("bad_val scalar present");
    assert_eq!(bad_val.2, None);

    let key_elem_a = consumer
        .entries
        .iter()
        .find(|(kind, name, _)| *kind == string_scalar && name == "a")
        .expect("complex key element a present");
    assert_eq!(key_elem_a.2, None);

    let empty_pair = consumer
        .entries
        .iter()
        .find(|(kind, name, ptr)| *kind == block_pair && name.is_empty() && ptr.is_some())
        .expect("explicit empty-string key pair has valid pointer");
    assert_eq!(empty_pair.2.as_deref(), Some("/"));

    let empty_val = consumer
        .entries
        .iter()
        .find(|(kind, name, _)| *kind == string_scalar && name == "empty_val")
        .expect("empty_val scalar present");
    assert_eq!(empty_val.2.as_deref(), Some("//nested"));

    let good_val = consumer
        .entries
        .iter()
        .find(|(kind, name, _)| *kind == string_scalar && name == "good_val")
        .expect("good_val scalar present");
    assert_eq!(good_val.2.as_deref(), Some("/ok"));

    let flat_storage = parse_flat_for_test(yaml);
    let parsed_view = flat_storage.parser.view();
    let table = pointer::build_pointer_table(
        parsed_view.tree.nodes,
        NodeFlagBits(parsed_view.node_flag_bits),
        parsed_view.block_scalars,
        SourceText(yaml),
    )
    .expect("build pointer table");
    let mut scratch = schemas::empty_pointer_scratch();
    let bad_pos = yaml.find("bad_val").expect("bad_val offset");
    let bad_node = find_node_for_span(
        parsed_view.tree.nodes,
        bad_pos,
        bad_pos + "bad_val".len(),
    );
    assert_eq!(
        pointer::resolve_pointer(&table, bad_node, &mut scratch),
        Ok(PointerLookup::Unrepresentable)
    );
    let empty_pos = yaml.find("empty_val").expect("empty_val offset");
    let empty_node = find_node_for_span(
        parsed_view.tree.nodes,
        empty_pos,
        empty_pos + "empty_val".len(),
    );
    assert_eq!(
        pointer::resolve_pointer(&table, empty_node, &mut scratch).map(|hit| match hit {
            PointerLookup::Found(s) => PointerLookup::Found(s.0.to_owned()),
            PointerLookup::Absent => PointerLookup::Absent,
            PointerLookup::Unrepresentable => PointerLookup::Unrepresentable,
        }),
        Ok(PointerLookup::Found("//nested".to_owned()))
    );
}

fn check_pointer_table_scaling_and_reuse() {
    let depth = 250_usize;
    let mut deep_yaml = String::with_capacity(depth * 2_usize + 8_usize);
    for _ in 0_usize..depth {
        deep_yaml.push('[');
    }
    deep_yaml.push_str("leaf");
    for _ in 0_usize..depth {
        deep_yaml.push(']');
    }
    deep_yaml.push('\n');
    let deep_storage = parse_flat_for_test(&deep_yaml);
    let deep_view = deep_storage.parser.view();
    let deep_table = pointer::build_pointer_table(
        deep_view.tree.nodes,
        NodeFlagBits(deep_view.node_flag_bits),
        deep_view.block_scalars,
        SourceText(&deep_yaml),
    )
    .expect("build deep pointer table");
    assert_eq!(
        deep_table.nodes.len(),
        depth,
        "node count must be strictly O(depth)"
    );
    assert_eq!(
        deep_table.segment_buf.0.len(),
        2_usize,
        "repeated /0 segments must be interned once"
    );
    let mut scratch = schemas::empty_pointer_scratch();
    let leaf_pos = deep_yaml.find("leaf").expect("leaf offset");
    let leaf_node = find_node_for_span(deep_view.tree.nodes, leaf_pos, leaf_pos + 4_usize);
    let expected_deep_ptr = "/0".repeat(depth);
    assert_eq!(
        pointer::resolve_pointer(&deep_table, leaf_node, &mut scratch).map(|hit| match hit {
            PointerLookup::Found(s) => PointerLookup::Found(s.0.to_owned()),
            PointerLookup::Absent => PointerLookup::Absent,
            PointerLookup::Unrepresentable => PointerLookup::Unrepresentable,
        }),
        Ok(PointerLookup::Found(expected_deep_ptr))
    );

    let wide_count = 500_usize;
    let mut wide_yaml = String::with_capacity(wide_count * 12_usize + 64_usize);
    for idx in 0_usize..wide_count {
        writeln!(wide_yaml, "k{idx}: v{idx}").expect("write wide key");
    }
    wide_yaml.push_str("\"~\": tilde\n\"/\": slash\n\"~0/1\": combo\n");
    let wide_storage = parse_flat_for_test(&wide_yaml);
    let wide_view = wide_storage.parser.view();
    let wide_table = pointer::build_pointer_table(
        wide_view.tree.nodes,
        NodeFlagBits(wide_view.node_flag_bits),
        wide_view.block_scalars,
        SourceText(&wide_yaml),
    )
    .expect("build wide pointer table");
    assert_eq!(wide_table.nodes.len(), wide_count + 3_usize);
    for (needle, expected) in [
        ("v0", "/k0"),
        ("v250", "/k250"),
        ("v499", "/k499"),
        ("tilde", "/~0"),
        ("slash", "/~1"),
        ("combo", "/~00~11"),
    ] {
        let pos = wide_yaml.find(needle).expect("needle offset");
        let node = find_node_for_span(wide_view.tree.nodes, pos, pos + needle.len());
        assert_eq!(
            pointer::resolve_pointer(&wide_table, node, &mut scratch).map(|hit| match hit {
                PointerLookup::Found(s) => PointerLookup::Found(s.0.to_owned()),
                PointerLookup::Absent => PointerLookup::Absent,
                PointerLookup::Unrepresentable => PointerLookup::Unrepresentable,
            }),
            Ok(PointerLookup::Found(expected.to_owned()))
        );
    }

    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();
    for (doc, expected_pairs) in [
        (
            b"first: 1\n".as_slice(),
            vec![("first".to_owned(), "/first".to_owned())],
        ),
        (
            b"\"a/b\":\n  \"c~d\": 2\n".as_slice(),
            vec![
                ("a/b".to_owned(), "/a~1b".to_owned()),
                ("c~d".to_owned(), "/a~1b/c~0d".to_owned()),
            ],
        ),
        (
            b"\"\": 3\n".as_slice(),
            vec![(String::new(), "/".to_owned())],
        ),
    ] {
        let mut consumer = FactBytesConsumer::default();
        let status = open_with_storage(&adapter, &mut consumer, &mut storage, "reuse.yaml", doc);
        assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
        assert_eq!(consumer.pairs_seen, expected_pairs);
    }
}

fn check_folded_block_scalars() {
    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();

    let cases: [(&str, &str); 9] = [
        ("description: >-\n  alpha\n\n  beta\n", "alpha\nbeta"),
        ("description: >-\n  alpha\n\n\n  beta\n", "alpha\n\nbeta"),
        ("description: >\n  a\n  b\n", "a b\n"),
        (
            "description: >-\n  alpha\n    indented\n  beta\n",
            "alpha\n  indented\nbeta",
        ),
        (
            "description: >-\n  alpha\n\n    indented\n\n  beta\n",
            "alpha\n\n  indented\n\nbeta",
        ),
        (
            "doc: >\n\n folded\n line\n\n next\n line\n   * bullet\n\n   * list\n   * lines\n\n last\n line\n",
            "\nfolded line\nnext line\n  * bullet\n\n  * list\n  * lines\n\nlast line\n",
        ),
        (
            "root:\n  description: >2-\n      indented\n    normal\n",
            "  indented\nnormal",
        ),
        ("description: >+\n  alpha\nnext: 1\n", "alpha\n"),
        ("description: >+\n  alpha\n\nnext: 1\n", "alpha\n\n"),
    ];

    for (yaml, expected) in cases {
        let mut reader = BlockScalarReader {
            decoded: Vec::new(),
        };
        let status = open_with_storage(
            &adapter,
            &mut reader,
            &mut storage,
            "folded.yaml",
            yaml.as_bytes(),
        );
        assert_eq!(status, Ok(SyntaxAcceptance::Accepted), "yaml:\n{yaml}");
        assert_eq!(
            reader.decoded,
            vec![expected.to_owned()],
            "decoded mismatch for yaml:\n{yaml}"
        );
    }
}

#[derive(Clone, Copy)]
enum Scenario {
    OpenFile(&'static str, &'static [u8]),
    FactBytesAndEnterAncestor,
    PointerTableSequencesEscaping,
    ComplexYamlKeys,
    PointerTableScalingAndReuse,
    StaticNameCapabilities,
    FoldedBlockScalars,
    ValidatorRejectionAbortsBeforeWalk,
}

type Input = Scenario;
type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_yaml_document"),
        word: Word::Succeeds,
        input: || Scenario::OpenFile("valid.yaml", b"ok: true\n"),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("with_fact_bytes_and_enter_ancestor_work"),
        word: Word::Succeeds,
        input: || Scenario::FactBytesAndEnterAncestor,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("pointer_table_handles_sequences_escaping_and_excluded_nodes"),
        word: Word::Succeeds,
        input: || Scenario::PointerTableSequencesEscaping,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("complex_yaml_keys_are_unrepresentable_and_never_alias_empty_string_key"),
        word: Word::Succeeds,
        input: || Scenario::ComplexYamlKeys,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("pointer_table_scales_linearly_for_deep_sequences_wide_maps_and_reuse"),
        word: Word::Succeeds,
        input: || Scenario::PointerTableScalingAndReuse,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("capabilities_declare_verbatim_or_backslash_escaped_static_names"),
        word: Word::Succeeds,
        input: || Scenario::StaticNameCapabilities,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("folded_block_scalars_decode_per_yaml_1_2_spec"),
        word: Word::Succeeds,
        input: || Scenario::FoldedBlockScalars,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("rejecting_dip_validator_aborts_before_walk_and_resets_storage"),
        word: Word::Succeeds,
        input: || Scenario::ValidatorRejectionAbortsBeforeWalk,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || Scenario::OpenFile("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_invalid_utf8_yaml"),
        word: Word::Refuses,
        input: || Scenario::OpenFile("bad.yaml", &[0xff_u8, 0xfe_u8]),
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::OpenFile(file, source) => {
            let adapter = super::factory::new(QuietKit);
            open_outbound(&adapter, NameText::from(file), ByteSlice::from(source))
        }
        Scenario::FactBytesAndEnterAncestor => {
            check_fact_bytes_and_enter_ancestor();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::PointerTableSequencesEscaping => {
            check_pointer_table_sequences_escaping();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::ComplexYamlKeys => {
            check_complex_yaml_keys();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::PointerTableScalingAndReuse => {
            check_pointer_table_scaling_and_reuse();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::StaticNameCapabilities => {
            let provider = crate::factory::new(QuietKit);
            assert_eq!(
                provider.capabilities().static_name_raw_bytes,
                RawNameNormalization::VerbatimOrBackslashEscaped
            );
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::FoldedBlockScalars => {
            check_folded_block_scalars();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::ValidatorRejectionAbortsBeforeWalk => {
            let adapter = super::factory::new(QuietKit);
            let mut storage = adapter.storage();
            for mode in [
                RejectingFlatTreeValidator::RejectTree,
                RejectingFlatTreeValidator::RejectSpans,
            ] {
                let mut rejecting = RejectingValidatorConsumer {
                    mode,
                    walk_calls: 0_usize,
                };
                let rejected = open_with_storage(
                    &adapter,
                    &mut rejecting,
                    &mut storage,
                    "checked.yaml",
                    b"# note\nkey: value\n",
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
                    storage.parser.tree().nodes.is_empty() && storage.comments.is_empty(),
                    "rejecting DIP validator ({mode:?}) must reset parser storage"
                );
            }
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
