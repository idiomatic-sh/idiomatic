//! Round 6 regression proofs for R6.06 (128 KiB stack O(1)-stack parsing), R6.20 (checked validation),
//! R6.21 (typed structural `ExpressionKey`), and R6.22 (YAML 1.2 multiline quoted scalar line folding).

use super::adapter::SyntaxTreeTsYamlAdapter;
use super::schemas;
use super::types::{FlatYamlNode, SourceText, SpanError};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::fmt::Write as _;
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
use ryo_language::{ByteSpan, FieldCode, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_parser::{
    FlatTree, NodeIndex, ParserSessionServicePort as _, ParserSource, SiblingPosition,
    SourceOffset, SourceSpan, validate_flat_tree,
};
use ryo_parser_yaml::{YamlField, YamlNodeKind, YamlParser, YamlSession};

#[derive(Default)]
struct FullWalkConsumer {
    node_count: usize,
    diag_count: usize,
}

struct FullWalk<'a, T>(&'a mut FullWalkConsumer, &'a T);

impl<'a, T> From<(&'a mut FullWalkConsumer, &'a T)> for FullWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FullWalkConsumer, &'a T)) -> Self {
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

impl TreeConsumerServicePort for FullWalkConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {
        self.diag_count += 1_usize;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FullWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FullWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            self.0.node_count += 1_usize;
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
        }
        Ok(())
    }
}

fn open_full_walk(
    adapter: &SyntaxTreeTsYamlAdapter<QuietKit>,
    storage: &mut super::types::TsYamlStorage,
    file: &str,
    yaml: &str,
) -> (Result<SyntaxAcceptance, WalkError>, FullWalkConsumer) {
    let mut consumer = FullWalkConsumer::default();
    let status = {
        let mut session =
            <SyntaxTreeTsYamlAdapter<QuietKit> as SyntaxTreeOutboundPort>::Session::from((
                adapter,
                &mut consumer,
                storage,
            ));
        session.open_tree(NameText::from(file), ByteSlice::from(yaml.as_bytes()))
    };
    (status, consumer)
}

fn run_on_128k_stack(name: &'static str, work: impl FnOnce() + Send + 'static) {
    let handle = std::thread::Builder::new()
        .name(name.to_owned())
        .stack_size(128_usize * 1024_usize)
        .spawn(work)
        .expect("spawn 128 KiB stack thread");
    handle
        .join()
        .expect("128 KiB stack thread must not overflow");
}

#[test]
fn r6_06_deep_flow_and_block_nesting_parse_on_128_kib_stack() {
    run_on_128k_stack("yaml-128k-depth-250-and-1000", || {
        let adapter = SyntaxTreeTsYamlAdapter::new(QuietKit);
        let mut storage = adapter.storage();

        for depth in [250_usize, 1_000_usize] {
            // 1. Nested flow sequences `[[[...leaf...]]]`.
            let flow_seq = format!("{}leaf{}\n", "[".repeat(depth), "]".repeat(depth));
            let (seq_status, seq_walked) =
                open_full_walk(&adapter, &mut storage, "seq.yaml", &flow_seq);
            assert_eq!(
                seq_status,
                Ok(SyntaxAcceptance::Accepted),
                "flow seq depth {depth}"
            );
            assert!(seq_walked.node_count > depth * 2_usize);

            // 2. Nested flow mappings `{a: {a: ...}}` and JSON-adjacent `{"a":{"a":...}}`.
            let flow_map = format!("{}1{}\n", "{a: ".repeat(depth), "}".repeat(depth));
            let (map_status, map_walked) =
                open_full_walk(&adapter, &mut storage, "map.yaml", &flow_map);
            assert_eq!(
                map_status,
                Ok(SyntaxAcceptance::Accepted),
                "flow map depth {depth}"
            );
            assert!(map_walked.node_count > depth * 3_usize);

            let json_map = format!("{}1{}\n", "{\"a\":".repeat(depth), "}".repeat(depth));
            let (jmap_status, jmap_walked) =
                open_full_walk(&adapter, &mut storage, "jmap.yaml", &json_map);
            assert_eq!(
                jmap_status,
                Ok(SyntaxAcceptance::Accepted),
                "json flow map depth {depth}"
            );
            assert!(jmap_walked.node_count > depth * 3_usize);

            // 3. Nested lone-entry flow mappings `{{{...leaf...}}}`.
            let lone_map = format!("{}leaf{}\n", "{".repeat(depth), "}".repeat(depth));
            let (lone_status, lone_walked) =
                open_full_walk(&adapter, &mut storage, "set.yaml", &lone_map);
            assert_eq!(
                lone_status,
                Ok(SyntaxAcceptance::Accepted),
                "flow set depth {depth}"
            );
            assert!(lone_walked.node_count > depth * 2_usize);

            // 4. Compact nested block sequences `- - - ... leaf`.
            let compact_bseq = format!("{}leaf\n", "- ".repeat(depth));
            let (bseq_status, bseq_walked) =
                open_full_walk(&adapter, &mut storage, "bseq.yaml", &compact_bseq);
            assert_eq!(
                bseq_status,
                Ok(SyntaxAcceptance::Accepted),
                "compact block seq depth {depth}"
            );
            assert!(bseq_walked.node_count > depth * 2_usize);

            // 5. Indented nested block mappings `k:\n k:\n  k:...`.
            let mut bmap = String::with_capacity(depth * (depth / 2_usize + 4_usize));
            for level in 0_usize..depth {
                for _ in 0_usize..level {
                    bmap.push(' ');
                }
                bmap.push_str("k:\n");
            }
            for _ in 0_usize..depth {
                bmap.push(' ');
            }
            bmap.push_str("leaf\n");
            let (bmap_status, bmap_walked) =
                open_full_walk(&adapter, &mut storage, "bmap.yaml", &bmap);
            assert_eq!(
                bmap_status,
                Ok(SyntaxAcceptance::Accepted),
                "block map depth {depth}"
            );
            assert!(bmap_walked.node_count > depth * 3_usize);

            // 6. Malformed deep unclosed flow sequence rejects cleanly without overflow.
            let bad_flow = format!("{}leaf\n", "[".repeat(depth));
            let (bad_status, bad_walked) =
                open_full_walk(&adapter, &mut storage, "bad.yaml", &bad_flow);
            assert_eq!(
                bad_status,
                Err(WalkError::Rejected),
                "malformed depth {depth}"
            );
            assert_eq!(bad_walked.diag_count, 1_usize);
        }

        // 7. Storage reuse after deep rejection and deep parses still accepts ordinary YAML.
        let (status, walked) = open_full_walk(&adapter, &mut storage, "tiny.yaml", "ok: true\n");
        assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
        assert!(walked.node_count >= 5_usize);
    });
}

#[test]
fn r6_20_checked_validation_rejects_corrupted_arenas() {
    if let Some(over) = usize::try_from(u32::MAX)
        .ok()
        .and_then(|limit| limit.checked_add(1_usize))
    {
        assert_eq!(schemas::checked_u32(over), Err(WalkError::Library));
    }

    let invalid_node = FlatYamlNode::new(
        YamlNodeKind::StringScalar,
        YamlField::None,
        SourceSpan::new(SourceOffset::from(1_u32), SourceOffset::from(2_u32)),
        NodeIndex::try_from(1_u32).expect("idx"),
        SiblingPosition::Only,
    );
    assert_eq!(
        schemas::flat_text(invalid_node, SourceText("é")),
        Err(SpanError)
    );
    assert_eq!(
        schemas::flat_text(invalid_node, SourceText("")),
        Err(SpanError)
    );

    assert!(
        validate_flat_tree(
            FlatTree::<YamlNodeKind, YamlField>::from_slice(&[]),
            ParserSource::from("")
        )
        .is_err()
    );
    let bad_root = [FlatYamlNode::new(
        YamlNodeKind::Stream,
        YamlField::None,
        SourceSpan::new(SourceOffset::ZERO, SourceOffset::from(1_u32)),
        NodeIndex::try_from(2_u32).expect("idx"),
        SiblingPosition::Only,
    )];
    assert!(validate_flat_tree(FlatTree::from_slice(&bad_root), ParserSource::from("a")).is_err());
}

#[test]
fn r6_20_directives_have_exact_non_zero_source_spans() {
    let yaml = "%YAML 1.2\n%TAG !e! tag:example.com,2000:app/\n%CUSTOM p1 p2\n---\na: 1\n";
    let mut storage = schemas::new_storage();
    {
        let mut session = YamlSession::from((&YamlParser, &mut storage.parser));
        let _parsed = session
            .parse(ParserSource::from(yaml))
            .expect("parse directives");
    }

    let mut dir_slices = Vec::new();
    for &flat in storage.parser.tree().as_slice() {
        if matches!(
            flat.kind(),
            YamlNodeKind::YamlVersion
                | YamlNodeKind::TagHandle
                | YamlNodeKind::TagPrefix
                | YamlNodeKind::DirectiveName
                | YamlNodeKind::DirectiveParameter
        ) {
            let text = schemas::flat_text(flat, SourceText(yaml)).expect("exact directive slice");
            assert!(
                flat.end() > flat.start(),
                "directive child span must be non-zero"
            );
            dir_slices.push((flat.kind(), text));
        }
    }
    assert_eq!(
        dir_slices,
        vec![
            (YamlNodeKind::YamlVersion, "1.2"),
            (YamlNodeKind::TagHandle, "!e!"),
            (YamlNodeKind::TagPrefix, "tag:example.com,2000:app/"),
            (YamlNodeKind::DirectiveName, "%CUSTOM"),
            (YamlNodeKind::DirectiveParameter, "p1"),
            (YamlNodeKind::DirectiveParameter, "p2"),
        ]
    );
}

#[derive(Default)]
struct ExprKeyCollector {
    doc_key: Option<String>,
    root_val_key: Option<String>,
    item_keys: Vec<String>,
}

struct ExprKeyWalk<'a, T>(&'a mut ExprKeyCollector, &'a T);

impl<'a, T> From<(&'a mut ExprKeyCollector, &'a T)> for ExprKeyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ExprKeyCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ExprKeyCollector {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = ExprKeyWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ExprKeyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let doc_k = syntax_types::kind_bits(Kind::Node(Node::Document));
        let item_k = syntax_types::kind_bits(Kind::Node(Node::BlockSequenceItem));
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            let kind = self.1.node_kind(node);
            if kind == doc_k {
                if let SyntaxValue::Expression(expr) =
                    self.1.fact(node, SyntaxProperty::ExpressionKey)?
                {
                    self.0.doc_key = Some(expr.shape.to_string());
                }
                kids.clear();
                self.1.children(node, &mut kids);
                if let Some(&body) = kids.last()
                    && let SyntaxValue::Expression(expr) =
                        self.1.fact(body, SyntaxProperty::ExpressionKey)?
                {
                    self.0.root_val_key = Some(expr.shape.to_string());
                }
            }
            if kind == item_k
                && let SyntaxValue::Expression(expr) =
                    self.1.fact(node, SyntaxProperty::ExpressionKey)?
            {
                self.0.item_keys.push(expr.shape.to_string());
            }
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
        }
        Ok(())
    }
}

fn root_expr_key(yaml: &str) -> String {
    let adapter = SyntaxTreeTsYamlAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let mut collector = ExprKeyCollector::default();
    let status = {
        let mut session =
            <SyntaxTreeTsYamlAdapter<QuietKit> as SyntaxTreeOutboundPort>::Session::from((
                &adapter,
                &mut collector,
                &mut storage,
            ));
        session.open_tree(
            NameText::from("expr.yaml"),
            ByteSlice::from(yaml.as_bytes()),
        )
    };
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted), "yaml:\n{yaml}");
    assert_eq!(
        collector.doc_key, None,
        "Document node itself must return Absent, never empty ExpressionKey"
    );
    collector
        .root_val_key
        .expect("root value node must yield typed ExpressionKey")
}

#[test]
fn r6_21_expression_keys_preserve_typed_mapping_and_set_identities() {
    // 1. Implicit/set-style flow mappings `{a}` vs `{b}` MUST be distinct and NEVER `{}`.
    let key_a = root_expr_key("{a}\n");
    let key_b = root_expr_key("{b}\n");
    let key_a_null = root_expr_key("{a: null}\n");
    let key_empty = root_expr_key("{}\n");
    assert_ne!(key_a, key_b);
    assert_ne!(key_a, key_empty);
    assert_ne!(key_b, key_empty);
    assert_eq!(key_a, key_a_null);

    // 2. Sequence keys must remain distinct.
    let seq_12 = root_expr_key("? [1, 2]\n: v\n");
    let seq_13 = root_expr_key("? [1, 3]\n: v\n");
    let empty_str_key = root_expr_key("\"\": v\n");
    assert_ne!(seq_12, seq_13);
    assert_ne!(seq_12, empty_str_key);

    // 3. Mapping keys must remain distinct AND order-independent inside the key.
    let map_x = root_expr_key("? {x: 1}\n: v\n");
    let map_y = root_expr_key("? {y: 1}\n: v\n");
    let map_ab = root_expr_key("? {a: 1, b: 2}\n: v\n");
    let map_ba = root_expr_key("? {b: 2, a: 1}\n: v\n");
    assert_ne!(map_x, map_y);
    assert_eq!(map_ab, map_ba);

    // 4. Tagged keys and values preserve explicit tag identity.
    let tag_a = root_expr_key("!a x\n");
    let tag_b = root_expr_key("!b x\n");
    let untagged = root_expr_key("x\n");
    let str_tag_1 = root_expr_key("!!str 1\n");
    let int_1 = root_expr_key("1\n");
    assert_ne!(tag_a, tag_b);
    assert_ne!(tag_a, untagged);
    assert_ne!(str_tag_1, int_1);
    assert_ne!(root_expr_key("{!a k: 1}\n"), root_expr_key("{!b k: 1}\n"));

    // 5. Non-string scalar keys remain distinct from string equivalents and null/empty.
    assert_ne!(root_expr_key("{1: a}\n"), root_expr_key("{\"1\": a}\n"));
    assert_ne!(
        root_expr_key("{true: a}\n"),
        root_expr_key("{\"true\": a}\n")
    );
    assert_ne!(
        root_expr_key("{null: a}\n"),
        root_expr_key("{\"null\": a}\n")
    );
    assert_ne!(root_expr_key("{null: a}\n"), root_expr_key("{\"\": a}\n"));
    assert_ne!(root_expr_key(": a\n"), root_expr_key("\"\": a\n"));
    assert_eq!(root_expr_key("{0x10: a}\n"), root_expr_key("{16: a}\n"));
}

#[derive(Default)]
struct QuotedFoldConsumer {
    val_decoded: Vec<String>,
    val_escaped: Vec<i64>,
    val_expr_keys: Vec<String>,
    key_pointers: Vec<String>,
    key_static_names: Vec<String>,
}

struct QuotedFoldWalk<'a, T>(&'a mut QuotedFoldConsumer, &'a T);

impl<'a, T> From<(&'a mut QuotedFoldConsumer, &'a T)> for QuotedFoldWalk<'a, T> {
    fn from((consumer, tree): (&'a mut QuotedFoldConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for QuotedFoldConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = QuotedFoldWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for QuotedFoldWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let pair_k = syntax_types::kind_bits(Kind::Node(Node::BlockMappingPair));
        let val_field = FieldCode::from(Field::Value);
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == pair_k {
                if let SyntaxValue::Text(name) = self.1.fact(node, SyntaxProperty::StaticName)? {
                    self.0.key_static_names.push(name.to_string());
                }
                if let SyntaxValue::Text(ptr) = self.1.fact(node, SyntaxProperty::QualifiedName)? {
                    self.0.key_pointers.push(ptr.to_string());
                }
                let mut vals = Vec::new();
                self.1.field_children(node, val_field, &mut vals);
                let val = vals[0];
                let SyntaxValue::Text(decoded) = self.1.fact(val, SyntaxProperty::StringDecoded)?
                else {
                    panic!("expected StringDecoded");
                };
                let FactBytesMatch::Found(from_bytes) =
                    self.1
                        .with_fact_bytes(val, SyntaxProperty::StringDecoded, |bytes| {
                            str::from_utf8(bytes).expect("utf8").to_owned()
                        })?
                else {
                    panic!("expected with_fact_bytes Found");
                };
                assert_eq!(decoded.as_str(), from_bytes.as_str());
                let SyntaxValue::Number(esc) = self.1.fact(val, SyntaxProperty::StringEscaped)?
                else {
                    panic!("expected StringEscaped");
                };
                let SyntaxValue::Expression(expr) =
                    self.1.fact(val, SyntaxProperty::ExpressionKey)?
                else {
                    panic!("expected ExpressionKey");
                };
                self.0.val_decoded.push(from_bytes);
                self.0.val_escaped.push(i64::from(esc));
                self.0.val_expr_keys.push(expr.shape.to_string());
            }
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
        }
        Ok(())
    }
}

#[test]
fn r6_22_multiline_single_and_double_quoted_scalars_fold_per_yaml_1_2() {
    let adapter = SyntaxTreeTsYamlAdapter::new(QuietKit);
    let mut storage = adapter.storage();

    // Exact byte-level folding cases for BOTH double-quoted and single-quoted scalars.
    let cases: [(&str, &str, i64); 17] = [
        ("k: \"a\n  b\"\n", "a b", 0_i64),
        ("k: 'a\n  b'\n", "a b", 0_i64),
        ("k: \"a   \n  \tb\"\n", "a b", 0_i64),
        ("k: 'a   \n  \tb'\n", "a b", 0_i64),
        ("k: \"a\n\n  b\"\n", "a\nb", 0_i64),
        ("k: 'a\n\n  b'\n", "a\nb", 0_i64),
        ("k: \"a\n\n\n  b\"\n", "a\n\nb", 0_i64),
        ("k: 'a\n\n\n  b'\n", "a\n\nb", 0_i64),
        ("k: \"a\n  \n  b\"\n", "a\nb", 0_i64),
        ("k: 'a\n  \n  b'\n", "a\nb", 0_i64),
        ("k: \"a\r\n  b\"\n", "a b", 0_i64),
        ("k: \"a\\\n  b\"\n", "ab", 1_i64),
        ("k: \"a\\\r\n  b\"\n", "ab", 1_i64),
        ("k: \"a  \\\n  b\"\n", "a  b", 1_i64),
        ("k: \"a\\\n\n  b\"\n", "a\nb", 1_i64),
        ("k: \"a\\ \n  b\"\n", "a  b", 1_i64),
        ("k: 'it''s  \n  fine'\n", "it's fine", 1_i64),
    ];

    for (yaml, expected, expected_escaped) in cases {
        let mut consumer = QuotedFoldConsumer::default();
        let status = {
            let mut session =
                <SyntaxTreeTsYamlAdapter<QuietKit> as SyntaxTreeOutboundPort>::Session::from((
                    &adapter,
                    &mut consumer,
                    &mut storage,
                ));
            session.open_tree(
                NameText::from("fold.yaml"),
                ByteSlice::from(yaml.as_bytes()),
            )
        };
        assert_eq!(status, Ok(SyntaxAcceptance::Accepted), "yaml:\n{yaml}");
        assert_eq!(
            consumer.val_decoded,
            vec![expected.to_owned()],
            "decoded byte mismatch for yaml:\n{yaml}"
        );
        assert_eq!(
            consumer.val_escaped,
            vec![expected_escaped],
            "StringEscaped mismatch for yaml:\n{yaml}"
        );
    }

    // YAML 1.2 Spec Example 7.6 & 7.12: leading/trailing spaces on first/last line preserved.
    // Inside a mapping value at indent 0, continuation lines require >= 1 space before any tab.
    let double_spec = "k: \" 1st non-empty\n\n 2nd non-empty \n \t3rd non-empty \"\n";
    let single_spec = "k: ' 1st non-empty\n\n 2nd non-empty \n \t3rd non-empty '\n";
    let expected_spec = " 1st non-empty\n2nd non-empty 3rd non-empty ";
    for yaml in [double_spec, single_spec] {
        let mut consumer = QuotedFoldConsumer::default();
        let status = {
            let mut session =
                <SyntaxTreeTsYamlAdapter<QuietKit> as SyntaxTreeOutboundPort>::Session::from((
                    &adapter,
                    &mut consumer,
                    &mut storage,
                ));
            session.open_tree(
                NameText::from("spec.yaml"),
                ByteSlice::from(yaml.as_bytes()),
            )
        };
        assert_eq!(status, Ok(SyntaxAcceptance::Accepted), "yaml:\n{yaml}");
        assert_eq!(consumer.val_decoded, vec![expected_spec.to_owned()]);
    }
}

#[test]
fn r6_22_multiline_quoted_keys_and_spec_examples_fold_consistently() {
    let adapter = SyntaxTreeTsYamlAdapter::new(QuietKit);
    let mut storage = adapter.storage();

    // Root-level YAML 1.2 Spec Example 7.6/7.12 (indent -1 allows leading tab at column 0).
    let root_double = "\" 1st non-empty\n\n 2nd non-empty \n\t3rd non-empty \"\n";
    let root_single = "' 1st non-empty\n\n 2nd non-empty \n\t3rd non-empty '\n";
    assert_eq!(
        root_expr_key(root_double),
        root_expr_key("\" 1st non-empty\\n2nd non-empty 3rd non-empty \"\n")
    );
    assert_eq!(root_expr_key(root_double), root_expr_key(root_single));

    // Multiline quoted scalars produce identical ExpressionKey and RFC 6901 QualifiedName pointers.
    let folded_val_eq = root_expr_key("\"a\n  b\"\n");
    let plain_val_eq = root_expr_key("\"a b\"\n");
    let cont_val_eq = root_expr_key("\"a\\\n  b\"\n");
    let ab_val_eq = root_expr_key("\"ab\"\n");
    assert_eq!(folded_val_eq, plain_val_eq);
    assert_eq!(cont_val_eq, ab_val_eq);

    let key_yaml = "? \"foo\n  bar\"\n: \"x\"\n? \"a\\\n  b\"\n: \"y\"\n? 'p\n\n  q'\n: \"z\"\n";
    let mut consumer = QuotedFoldConsumer::default();
    let status = {
        let mut session =
            <SyntaxTreeTsYamlAdapter<QuietKit> as SyntaxTreeOutboundPort>::Session::from((
                &adapter,
                &mut consumer,
                &mut storage,
            ));
        session.open_tree(
            NameText::from("keys.yaml"),
            ByteSlice::from(key_yaml.as_bytes()),
        )
    };
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(
        consumer.key_static_names,
        vec!["foo bar".to_owned(), "ab".to_owned(), "p\nq".to_owned()]
    );
    assert_eq!(
        consumer.key_pointers,
        vec!["/foo bar".to_owned(), "/ab".to_owned(), "/p\nq".to_owned()]
    );

    // Unused fmt::Write import guard via a realistic multi-key build.
    let mut built = String::new();
    writeln!(built, "x: \"a\n  b\"").expect("write");
    assert_eq!(root_expr_key(&built), "{\"x\":\"a b\"}");
}

#[test]
fn r6_06_deep_pointer_and_expr_key_passes_run_on_128_kib_stack() {
    run_on_128k_stack("yaml-128k-deep-facts", || {
        let depth = 250_usize;
        let flow_seq = format!("{}leaf{}\n", "[".repeat(depth), "]".repeat(depth));
        let key_seq = root_expr_key(&flow_seq);
        assert!(key_seq.starts_with("[[[["));
        assert!(key_seq.ends_with("]]]]"));

        let flow_map = format!("{}1{}\n", "{a: ".repeat(depth), "}".repeat(depth));
        let key_map = root_expr_key(&flow_map);
        assert!(key_map.starts_with("{\"a\":{\"a\":"));
    });
}
