//! Comprehensive contract, 128 KiB deep-stack, RFC 8259 strictness, JSONC, and walker tests.

use crate::{JsonEscapeState, JsonField, JsonNodeKind, JsonParserStorage, RETAIN_NODE_CAP};
use ryo_parser::{
    BufferCapacity, DEEP_NESTING_DEPTH, FlatNode, FlatPreorderWalk, FlatVisitorServicePort,
    LeafClass, NodeCount, NodeIndex, ParseError, ParsedTree, ParserContractSamples,
    ParserServicePort, ParserSessionServicePort, ParserSource, SHALLOW_NESTING_DEPTH, SiblingLink,
    SiblingPosition, WalkControl, WalkInterest,
};

struct JsonTestParser;

struct JsonTestSession<'a>(&'a mut JsonParserStorage);

impl<'a> From<(&'a JsonTestParser, &'a mut JsonParserStorage)> for JsonTestSession<'a> {
    fn from((_parser, storage): (&'a JsonTestParser, &'a mut JsonParserStorage)) -> Self {
        Self(storage)
    }
}

impl ParserServicePort for JsonTestParser {
    type Kind = JsonNodeKind;
    type Field = JsonField;
    type Storage = JsonParserStorage;
    type Extra = ();
    type Session<'a> = JsonTestSession<'a>;

    fn storage(&self) -> Self::Storage {
        JsonParserStorage::empty()
    }
}

impl ParserSessionServicePort<JsonNodeKind, JsonField, ()> for JsonTestSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        self.0.parse_strict(source)
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.0.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.0.reset_storage();
    }
}

struct JsoncTestParser;

struct JsoncTestSession<'a>(&'a mut JsonParserStorage);

impl<'a> From<(&'a JsoncTestParser, &'a mut JsonParserStorage)> for JsoncTestSession<'a> {
    fn from((_parser, storage): (&'a JsoncTestParser, &'a mut JsonParserStorage)) -> Self {
        Self(storage)
    }
}

impl ParserServicePort for JsoncTestParser {
    type Kind = JsonNodeKind;
    type Field = JsonField;
    type Storage = JsonParserStorage;
    type Extra = ();
    type Session<'a> = JsoncTestSession<'a>;

    fn storage(&self) -> Self::Storage {
        JsonParserStorage::empty()
    }
}

impl ParserSessionServicePort<JsonNodeKind, JsonField, ()> for JsoncTestSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        self.0.parse_jsonc(source)
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.0.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.0.reset_storage();
    }
}

struct CountingVisitor {
    entered: usize,
    left: usize,
    leaves: usize,
}

impl FlatVisitorServicePort<JsonNodeKind, JsonField> for CountingVisitor {
    type Error = ();

    fn interest(&self, _kind: JsonNodeKind) -> WalkInterest {
        WalkInterest::Visit
    }

    fn enter(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<JsonNodeKind, JsonField>,
    ) -> Result<WalkControl, Self::Error> {
        self.entered += 1_usize;
        Ok(WalkControl::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _index: NodeIndex,
        _kind: JsonNodeKind,
    ) -> Result<WalkControl, Self::Error> {
        self.entered += 1_usize;
        Ok(WalkControl::Descend)
    }

    fn visit_leaf(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<JsonNodeKind, JsonField>,
    ) -> Result<(), Self::Error> {
        self.leaves += 1_usize;
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {
        self.left += 1_usize;
    }
}

fn nested_arrays(depth: usize) -> String {
    let mut out = String::with_capacity(depth * 2_usize + 1_usize);
    for _ in 0_usize..depth {
        out.push('[');
    }
    out.push('0');
    for _ in 0_usize..depth {
        out.push(']');
    }
    out
}

fn nested_arrays_unclosed(depth: usize) -> String {
    let mut out = String::with_capacity(depth);
    for _ in 0_usize..depth {
        out.push('[');
    }
    out
}

fn nested_objects(depth: usize) -> String {
    let mut out = String::with_capacity(depth * 6_usize + 1_usize);
    for _ in 0_usize..depth {
        out.push_str("{\"a\":");
    }
    out.push('1');
    for _ in 0_usize..depth {
        out.push('}');
    }
    out
}

fn nested_objects_unclosed(depth: usize) -> String {
    let mut out = String::with_capacity(depth * 5_usize);
    for _ in 0_usize..depth {
        out.push_str("{\"a\":");
    }
    out
}

fn huge_json_array(count: usize) -> String {
    let mut out = String::with_capacity(count * 12_usize + 2_usize);
    out.push('[');
    for idx in 0_usize..count {
        if idx > 0_usize {
            out.push(',');
        }
        out.push_str("{\"k\":1}");
    }
    out.push(']');
    out
}

#[test]
fn flat_node_is_16_bytes() {
    assert_eq!(
        size_of::<FlatNode<JsonNodeKind, JsonField>>(),
        16_usize,
        "FlatNode<JsonNodeKind, JsonField> must stay exactly 16 bytes"
    );
    assert_eq!(size_of::<JsonNodeKind>(), 1_usize);
    assert_eq!(size_of::<JsonField>(), 1_usize);
}

#[test]
fn strict_json_passes_contract_invariants_arrays_and_objects() {
    let deep_arr_250 = nested_arrays(SHALLOW_NESTING_DEPTH);
    let deep_arr_1000 = nested_arrays(DEEP_NESTING_DEPTH);
    let unclosed_arr_250 = nested_arrays_unclosed(SHALLOW_NESTING_DEPTH);
    let unclosed_arr_1000 = nested_arrays_unclosed(DEEP_NESTING_DEPTH);
    let deep_obj_250 = nested_objects(SHALLOW_NESTING_DEPTH);
    let deep_obj_1000 = nested_objects(DEEP_NESTING_DEPTH);
    let unclosed_obj_250 = nested_objects_unclosed(SHALLOW_NESTING_DEPTH);
    let unclosed_obj_1000 = nested_objects_unclosed(DEEP_NESTING_DEPTH);
    let huge = huge_json_array(20_000_usize);

    let valid = [
        ParserSource::from("{}"),
        ParserSource::from("[]"),
        ParserSource::from("true"),
        ParserSource::from("false"),
        ParserSource::from("null"),
        ParserSource::from("-0.125e+10"),
        ParserSource::from(
            "{\"α\":\"β 🚀\",\"esc\":\"line\\n\\uD83D\\uDE00\",\"arr\":[1,2,3],\"nested\":{\"k\":true}}",
        ),
    ];
    let malformed = [
        ParserSource::from(""),
        ParserSource::from("   \t\r\n"),
        ParserSource::from("{bad"),
        ParserSource::from("{\"a\": 1,}"),
        ParserSource::from("[1, 2,]"),
        ParserSource::from("// comment\n{}"),
        ParserSource::from("/* block */{}"),
        ParserSource::from("{\"a\": \"line\nbreak\"}"),
        ParserSource::from("{\"a\": \"\\uD800\"}"),
        ParserSource::from("{\"a\": \"\\uDC00\"}"),
        ParserSource::from("{\"a\": 01}"),
        ParserSource::from("{\"a\": 1.}"),
        ParserSource::from("{\"a\": 1e}"),
        ParserSource::from("trueX"),
        ParserSource::from("{\"a\":1} trailing"),
        ParserSource::from("α"),
    ];

    let array_samples = ParserContractSamples {
        valid_samples: &valid,
        malformed_samples: &malformed,
        deep_valid_250: ParserSource::from(deep_arr_250.as_str()),
        deep_valid_1000: ParserSource::from(deep_arr_1000.as_str()),
        deep_unclosed_250: ParserSource::from(unclosed_arr_250.as_str()),
        deep_unclosed_1000: ParserSource::from(unclosed_arr_1000.as_str()),
        huge_valid_sample: ParserSource::from(huge.as_str()),
        small_valid_sample: ParserSource::from("{\"ok\":true}"),
        max_retained_capacity: BufferCapacity::from(RETAIN_NODE_CAP),
    };
    let array_outcome = ryo_parser::check_parser_invariants(&JsonTestParser, &array_samples);
    assert_eq!(
        array_outcome,
        Ok(()),
        "strict JsonParser must satisfy all contract invariants on nested arrays"
    );

    let object_samples = ParserContractSamples {
        valid_samples: &valid,
        malformed_samples: &malformed,
        deep_valid_250: ParserSource::from(deep_obj_250.as_str()),
        deep_valid_1000: ParserSource::from(deep_obj_1000.as_str()),
        deep_unclosed_250: ParserSource::from(unclosed_obj_250.as_str()),
        deep_unclosed_1000: ParserSource::from(unclosed_obj_1000.as_str()),
        huge_valid_sample: ParserSource::from(huge.as_str()),
        small_valid_sample: ParserSource::from("[1]"),
        max_retained_capacity: BufferCapacity::from(RETAIN_NODE_CAP),
    };
    let object_outcome = ryo_parser::check_parser_invariants(&JsonTestParser, &object_samples);
    assert_eq!(
        object_outcome,
        Ok(()),
        "strict JsonParser must satisfy all contract invariants on nested objects"
    );
}

#[test]
fn jsonc_passes_contract_invariants_arrays_and_objects() {
    let deep_arr_250 = nested_arrays(SHALLOW_NESTING_DEPTH);
    let deep_arr_1000 = nested_arrays(DEEP_NESTING_DEPTH);
    let unclosed_arr_250 = nested_arrays_unclosed(SHALLOW_NESTING_DEPTH);
    let unclosed_arr_1000 = nested_arrays_unclosed(DEEP_NESTING_DEPTH);
    let deep_obj_250 = nested_objects(SHALLOW_NESTING_DEPTH);
    let deep_obj_1000 = nested_objects(DEEP_NESTING_DEPTH);
    let unclosed_obj_250 = nested_objects_unclosed(SHALLOW_NESTING_DEPTH);
    let unclosed_obj_1000 = nested_objects_unclosed(DEEP_NESTING_DEPTH);
    let huge = huge_json_array(20_000_usize);

    let valid = [
        ParserSource::from(""),
        ParserSource::from("  /* comment only */ // eof"),
        ParserSource::from("// header\n{\"a\": 1, /* trailing */ }"),
        ParserSource::from("[1, 2, ]"),
        ParserSource::from("\u{00A0}{\"α\": \"β\\n🚀\",}"),
    ];
    let malformed = [
        ParserSource::from("/* unterminated block"),
        ParserSource::from("{\"a\": 1,,}"),
        ParserSource::from("[1, 2,,]"),
        ParserSource::from("{\"a\": \"\\q\"}"),
        ParserSource::from("{bad"),
        ParserSource::from("1 2"),
    ];

    let array_samples = ParserContractSamples {
        valid_samples: &valid,
        malformed_samples: &malformed,
        deep_valid_250: ParserSource::from(deep_arr_250.as_str()),
        deep_valid_1000: ParserSource::from(deep_arr_1000.as_str()),
        deep_unclosed_250: ParserSource::from(unclosed_arr_250.as_str()),
        deep_unclosed_1000: ParserSource::from(unclosed_arr_1000.as_str()),
        huge_valid_sample: ParserSource::from(huge.as_str()),
        small_valid_sample: ParserSource::from("{/*ok*/}"),
        max_retained_capacity: BufferCapacity::from(RETAIN_NODE_CAP),
    };
    let array_outcome = ryo_parser::check_parser_invariants(&JsoncTestParser, &array_samples);
    assert_eq!(
        array_outcome,
        Ok(()),
        "JsoncParser must satisfy all contract invariants on nested arrays"
    );

    let object_samples = ParserContractSamples {
        valid_samples: &valid,
        malformed_samples: &malformed,
        deep_valid_250: ParserSource::from(deep_obj_250.as_str()),
        deep_valid_1000: ParserSource::from(deep_obj_1000.as_str()),
        deep_unclosed_250: ParserSource::from(unclosed_obj_250.as_str()),
        deep_unclosed_1000: ParserSource::from(unclosed_obj_1000.as_str()),
        huge_valid_sample: ParserSource::from(huge.as_str()),
        small_valid_sample: ParserSource::from("[1,]"),
        max_retained_capacity: BufferCapacity::from(RETAIN_NODE_CAP),
    };
    let object_outcome = ryo_parser::check_parser_invariants(&JsoncTestParser, &object_samples);
    assert_eq!(
        object_outcome,
        Ok(()),
        "JsoncParser must satisfy all contract invariants on nested objects"
    );
}

#[test]
fn strict_json_enforces_rfc_8259_whitespace() {
    let mut storage = JsonParserStorage::empty();
    for ok in [
        "[ \t\r\n1]",
        " \t\r\n{\"a\"\t:\r\n1}\n ",
        "[\u{0020}\u{0009}\u{000A}\u{000D}true]",
    ] {
        let parsed = storage
            .parse_strict(ParserSource::from(ok))
            .expect("valid RFC 8259 whitespace must parse");
        assert_eq!(
            ryo_parser::validate_flat_tree(parsed.tree, ParserSource::from(ok)),
            Ok(())
        );
    }
    for bad in [
        "[\x0b1]",
        "[\x0c1]",
        "[\u{00A0}1]",
        "[\u{FEFF}1]",
        "[\u{2000}1]",
        "\x0b1",
        "1\x0c",
        "\u{00A0}1",
        "1\u{00A0}",
    ] {
        let err = storage.parse_strict(ParserSource::from(bad));
        assert!(
            matches!(err, Err(ParseError::Syntax { .. })),
            "strict JSON must reject non-RFC 8259 whitespace: {bad:?}"
        );
    }
}

#[test]
fn escape_classification_and_sibling_positions() {
    let mut storage = JsonParserStorage::empty();
    let sample = ParserSource::from("{\"plain\":\"abc\",\"esc\":\"a\\nb\",\"arr\":[1,2,3]}");
    {
        let parsed = storage.parse_strict(sample).expect("sample must parse");
        assert_eq!(parsed.tree.node_count(), NodeCount::from(14_usize));
        let nodes = parsed.tree.as_slice();
        assert!(nodes.len() > 10_usize, "expected 14 flat nodes");
        assert_eq!(nodes[0].kind(), JsonNodeKind::JsonText);
        assert_eq!(nodes[0].sibling_position(), SiblingPosition::Only);
        assert_eq!(nodes[1].kind(), JsonNodeKind::Object);
        assert_eq!(nodes[1].field(), JsonField::Value);
        assert_eq!(nodes[2].kind(), JsonNodeKind::Member);
        assert_eq!(nodes[2].sibling_position(), SiblingPosition::First);
        assert_eq!(nodes[3].kind(), JsonNodeKind::String);
        assert_eq!(nodes[3].kind().escape_state(), JsonEscapeState::Plain);
        assert_eq!(nodes[3].field(), JsonField::Name);
        assert_eq!(nodes[4].kind(), JsonNodeKind::String);
        assert_eq!(nodes[4].field(), JsonField::Value);
        assert_eq!(nodes[5].kind(), JsonNodeKind::Member);
        assert_eq!(nodes[5].sibling_position(), SiblingPosition::Middle);
        assert_eq!(nodes[7].kind(), JsonNodeKind::EscapedString);
        assert_eq!(nodes[7].kind().escape_state(), JsonEscapeState::Escaped);
        assert_eq!(nodes[7].kind().leaf_class(), LeafClass::Leaf);
        assert_eq!(nodes[8].kind(), JsonNodeKind::Member);
        assert_eq!(nodes[8].sibling_position(), SiblingPosition::Last);
        assert_eq!(nodes[10].kind(), JsonNodeKind::Array);
        assert_eq!(nodes[10].kind().leaf_class(), LeafClass::Branch);
        assert_eq!(
            parsed.tree.first_child(NodeIndex::ROOT),
            Ok(SiblingLink::Node(NodeIndex::try_from(1_u32).expect("idx")))
        );
    }
    storage.reset_storage();
    assert!(storage.retained_capacity() <= BufferCapacity::from(RETAIN_NODE_CAP));
}

#[test]
fn flat_preorder_walk_traverses_parsed_json_with_balanced_leaves() {
    let mut storage = JsonParserStorage::empty();
    let source = ParserSource::from("{\"k\": [1, true, null, \"x\", {}]}");
    let parsed = storage.parse_jsonc(source).expect("valid jsonc");
    let mut visitor = CountingVisitor {
        entered: 0_usize,
        left: 0_usize,
        leaves: 0_usize,
    };
    assert_eq!(
        FlatPreorderWalk::new(parsed.tree, &mut visitor).run(),
        Ok(())
    );
    assert_eq!(visitor.entered, visitor.left, "balanced enter/leave calls");
    assert_eq!(
        visitor.entered + visitor.leaves,
        usize::from(parsed.tree.node_count()),
        "every node visited once"
    );
}
