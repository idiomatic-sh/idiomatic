//! Contract and unit proofs for `SyntaxTreeTsYamlAdapter`.

use super::passes::pointer::{PointerLookup, PointerTable};
use super::schemas;
use super::types::{FlatYamlNode, SourceText, YamlNode};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::fmt::Write as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FactBytesMatch, NodeFacts, NodeInterest, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_parser::{ParserSessionServicePort as _, ParserSource};
use ryo_parser_yaml::{YamlParser, YamlSession};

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
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = NoopWalk<'a, T>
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

fn parse_flat_for_test(yaml: &str) -> super::types::TsYamlStorage {
    let mut storage = schemas::new_storage();
    let mut session = YamlSession::from((&YamlParser, &mut storage.parser));
    let _parsed = session
        .parse(ParserSource::from(yaml))
        .expect("parse yaml fixture");
    storage
}

fn find_node_for_span(nodes: &[FlatYamlNode], start: usize, end: usize) -> YamlNode {
    let start_u32 = u32::try_from(start).expect("start u32");
    let end_u32 = u32::try_from(end).expect("end u32");
    let idx = nodes
        .iter()
        .enumerate()
        .rev()
        .find(|(_, flat)| u32::from(flat.start()) == start_u32 && u32::from(flat.end()) == end_u32)
        .map(|(idx, _)| u32::try_from(idx).expect("idx u32"))
        .expect("node matching exact byte span");
    YamlNode(idx)
}

type Input = (&'static str, &'static [u8]);
type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_yaml_document"),
        word: Word::Succeeds,
        input: || ("valid.yaml", b"ok: true\n"),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || ("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_invalid_utf8_yaml"),
        word: Word::Refuses,
        input: || ("bad.yaml", &[0xff_u8, 0xfe_u8]),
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

    fn enter(&mut self, node: T::Node, _facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let mut name = String::new();
        let _found_name = self
            .tree
            .with_fact_bytes(node, SyntaxProperty::StaticName, |bytes| {
                if let Ok(text) = str::from_utf8(bytes) {
                    name.push_str(text);
                }
            })?;
        let mut ptr = String::new();
        let _found_ptr =
            self.tree
                .with_fact_bytes(node, SyntaxProperty::QualifiedName, |bytes| {
                    if let Ok(text) = str::from_utf8(bytes) {
                        ptr.push_str(text);
                    }
                })?;
        self.out.pairs_seen.push((name, ptr));
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        node: T::Node,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        self.out.ancestors_entered += 1_usize;
        let _root_ptr =
            self.tree
                .with_fact_bytes(node, SyntaxProperty::QualifiedName, <[u8]>::len)?;
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: T::Node) {}

    fn visit_leaf(&mut self, _node: T::Node, _facts: NodeFacts) -> Result<(), WalkError> {
        Ok(())
    }
}

struct FactBytesWalk<'a, T>(&'a mut FactBytesConsumer, &'a T);

impl<'a, T> From<(&'a mut FactBytesConsumer, &'a T)> for FactBytesWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FactBytesConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FactBytesConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FactBytesWalk<'a, T>
    where
        Self: 'a;
}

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
        let mut session = P::Session::from((adapter, &mut consumer, &mut storage));
        session.open_tree(NameText::from("spec.yaml"), ByteSlice::from(yaml))
    };
    (status, consumer)
}

#[test]
fn with_fact_bytes_and_enter_ancestor_work() {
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

#[test]
fn pointer_table_handles_sequences_escaping_and_excluded_nodes() {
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

#[derive(Default)]
struct PointerAuditConsumer {
    /// Observed `(kind, static_name, qualified_name)` for all mapping pairs and string scalars.
    entries: Vec<(KindBits, String, Option<String>)>,
}

struct PointerAuditWalk<'a, T>(&'a mut PointerAuditConsumer, &'a T);

impl<'a, T> From<(&'a mut PointerAuditConsumer, &'a T)> for PointerAuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut PointerAuditConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for PointerAuditConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = PointerAuditWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for PointerAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let block_pair = syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair));
        let flow_pair = syntax_types::kind_bits(Kind::Node(Node::FlowPair));
        let string_scalar = syntax_types::kind_bits(Kind::Node(Node::StringScalar));
        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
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
                let ptr_bytes =
                    self.1
                        .with_fact_bytes(node, SyntaxProperty::QualifiedName, |bytes| {
                            str::from_utf8(bytes)
                                .expect("valid UTF-8 pointer")
                                .to_owned()
                        })?;
                match (&ptr_fact, ptr_bytes) {
                    (Some(expected), FactBytesMatch::Found(actual)) => {
                        assert_eq!(expected, &actual);
                    }
                    (None, FactBytesMatch::Absent) => {}
                    (expected, actual) => {
                        panic!("fact/with_fact_bytes mismatch: {expected:?} vs {actual:?}");
                    }
                }
                self.0.entries.push((kind, name, ptr_fact));
            }
            children.clear();
            self.1.children(node, &mut children);
            for child in children.iter().rev().copied() {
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
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(NameText::from(file), ByteSlice::from(yaml))
}

#[test]
fn complex_yaml_keys_are_unrepresentable_and_never_alias_empty_string_key() {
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

    // Verify PointerTable explicitly marks the complex-key subtree as Unrepresentable.
    let flat_storage = parse_flat_for_test(yaml);
    let parsed_view = flat_storage.parser.view();
    let table = PointerTable::build(
        parsed_view.tree.as_slice(),
        parsed_view.node_flags,
        parsed_view.block_scalars,
        SourceText(yaml),
    )
    .expect("build pointer table");
    let bad_pos = yaml.find("bad_val").expect("bad_val offset");
    let bad_node = find_node_for_span(
        parsed_view.tree.as_slice(),
        bad_pos,
        bad_pos + "bad_val".len(),
    );
    assert_eq!(
        table.with_pointer(bad_node, str::to_owned),
        Ok(PointerLookup::Unrepresentable)
    );
    let empty_pos = yaml.find("empty_val").expect("empty_val offset");
    let empty_node = find_node_for_span(
        parsed_view.tree.as_slice(),
        empty_pos,
        empty_pos + "empty_val".len(),
    );
    assert_eq!(
        table.with_pointer(empty_node, str::to_owned),
        Ok(PointerLookup::Found("//nested".to_owned()))
    );
}

#[test]
fn pointer_table_scales_linearly_for_deep_sequences_wide_maps_escapes_and_reuse() {
    // 1. Deep nested sequence: depth 250 must allocate exactly 250 PointerNodes and intern "/0" once (2 bytes).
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
    let deep_table = PointerTable::build(
        deep_view.tree.as_slice(),
        deep_view.node_flags,
        deep_view.block_scalars,
        SourceText(&deep_yaml),
    )
    .expect("build deep pointer table");
    let (node_count, seg_bytes) = deep_table.stats();
    assert_eq!(node_count, depth, "node count must be strictly O(depth)");
    assert_eq!(
        seg_bytes, 2_usize,
        "repeated /0 segments must be interned once"
    );
    let leaf_pos = deep_yaml.find("leaf").expect("leaf offset");
    let leaf_node = find_node_for_span(deep_view.tree.as_slice(), leaf_pos, leaf_pos + 4_usize);
    let expected_deep_ptr = "/0".repeat(depth);
    assert_eq!(
        deep_table.with_pointer(leaf_node, str::to_owned),
        Ok(PointerLookup::Found(expected_deep_ptr))
    );

    // 2. Wide mapping (500 keys) + RFC 6901 escapes (~0, ~1).
    let wide_count = 500_usize;
    let mut wide_yaml = String::with_capacity(wide_count * 12_usize + 64_usize);
    for idx in 0_usize..wide_count {
        writeln!(wide_yaml, "k{idx}: v{idx}").expect("write wide key");
    }
    wide_yaml.push_str("\"~\": tilde\n\"/\": slash\n\"~0/1\": combo\n");
    let wide_storage = parse_flat_for_test(&wide_yaml);
    let wide_view = wide_storage.parser.view();
    let wide_table = PointerTable::build(
        wide_view.tree.as_slice(),
        wide_view.node_flags,
        wide_view.block_scalars,
        SourceText(&wide_yaml),
    )
    .expect("build wide pointer table");
    let (wide_nodes, _) = wide_table.stats();
    assert_eq!(wide_nodes, wide_count + 3_usize);
    for (needle, expected) in [
        ("v0", "/k0"),
        ("v250", "/k250"),
        ("v499", "/k499"),
        ("tilde", "/~0"),
        ("slash", "/~1"),
        ("combo", "/~00~11"),
    ] {
        let pos = wide_yaml.find(needle).expect("needle offset");
        let node = find_node_for_span(wide_view.tree.as_slice(), pos, pos + needle.len());
        assert_eq!(
            wide_table.with_pointer(node, str::to_owned),
            Ok(PointerLookup::Found(expected.to_owned()))
        );
    }

    // 3. Repeated reader reuse across distinct documents on one worker TsYamlStorage.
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

#[test]
fn capabilities_declare_verbatim_or_backslash_escaped_static_names() {
    use ryo_language::walk::concepts::syntax_tree_provider::interface::{
        RawNameNormalization, SyntaxTreeProviderServicePort as _,
    };

    let provider = crate::factory::new(QuietKit);
    assert_eq!(
        provider.capabilities().static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
}

#[test]
fn folded_block_scalars_decode_per_yaml_1_2_spec() {
    struct BlockScalarReader {
        decoded: Vec<String>,
    }

    struct BlockScalarWalk<'a, T>(&'a mut BlockScalarReader, &'a T);

    impl<'a, T> From<(&'a mut BlockScalarReader, &'a T)> for BlockScalarWalk<'a, T> {
        fn from((consumer, tree): (&'a mut BlockScalarReader, &'a T)) -> Self {
            Self(consumer, tree)
        }
    }

    impl TreeConsumerServicePort for BlockScalarReader {
        fn finish_unreported(&mut self) {}
        fn syntax_diagnostic(&mut self, span: ByteSpan) {
            let ByteSpan { .. } = span;
        }
        type Walk<'a, T: SyntaxTreeServicePort + 'a>
            = BlockScalarWalk<'a, T>
        where
            Self: 'a;
    }

    impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BlockScalarWalk<'_, T> {
        fn run(&mut self) -> Result<(), WalkError> {
            let block_kind = syntax_types::kind_bits(Kind::Node(Node::BlockScalar));
            let mut stack = vec![self.1.root()];
            let mut kids = Vec::new();
            while let Some(node) = stack.pop() {
                if self.1.node_kind(node) == block_kind {
                    let SyntaxValue::Text(text) =
                        self.1.fact(node, SyntaxProperty::StringDecoded)?
                    else {
                        panic!("expected decoded StringDecoded text for BlockScalar");
                    };
                    let FactBytesMatch::Found(from_bytes) =
                        self.1
                            .with_fact_bytes(node, SyntaxProperty::StringDecoded, |bytes| {
                                str::from_utf8(bytes).expect("utf8 decoded").to_owned()
                            })?
                    else {
                        panic!("expected with_fact_bytes Found");
                    };
                    assert_eq!(text.as_str(), from_bytes.as_str());
                    self.0.decoded.push(from_bytes);
                }
                kids.clear();
                self.1.children(node, &mut kids);
                stack.extend(kids.iter().rev().copied());
            }
            Ok(())
        }
    }

    let adapter = super::factory::new(QuietKit);
    let mut storage = adapter.storage();

    let cases: [(&str, &str); 9] = [
        // Single blank line between folded paragraphs produces ONE newline, not two.
        ("description: >-\n  alpha\n\n  beta\n", "alpha\nbeta"),
        // Two blank lines between folded paragraphs produce TWO newlines.
        ("description: >-\n  alpha\n\n\n  beta\n", "alpha\n\nbeta"),
        // Adjacent normal folded lines fold to a single space, with clip trailing newline.
        ("description: >\n  a\n  b\n", "a b\n"),
        // Entering AND leaving a more-indented line preserve newlines (no space folding).
        (
            "description: >-\n  alpha\n    indented\n  beta\n",
            "alpha\n  indented\nbeta",
        ),
        // Blank lines surrounding a more-indented line add to the preserved break.
        (
            "description: >-\n  alpha\n\n    indented\n\n  beta\n",
            "alpha\n\n  indented\n\nbeta",
        ),
        // YAML 1.2 Spec Example 8.12 (leading empty line + folded + more-indented + bullets).
        (
            "doc: >\n\n folded\n line\n\n next\n line\n   * bullet\n\n   * list\n   * lines\n\n last\n line\n",
            "\nfolded line\nnext line\n  * bullet\n\n  * list\n  * lines\n\nlast line\n",
        ),
        // Explicit indentation indicator relative to enclosing mapping indent (`n = 2`, `+ 2 = 4`).
        (
            "root:\n  description: >2-\n      indented\n    normal\n",
            "  indented\nnormal",
        ),
        // Keep chomping (`>+`) with no trailing blank line keeps the single line break.
        ("description: >+\n  alpha\nnext: 1\n", "alpha\n"),
        // Keep chomping (`>+`) with one trailing blank line keeps both line breaks.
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
