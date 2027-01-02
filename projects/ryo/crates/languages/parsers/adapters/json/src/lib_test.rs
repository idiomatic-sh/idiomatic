//! Comprehensive contract, 128 KiB deep-stack, RFC 8259 strictness, JSONC, and walker tests.

use crate::{EscapeState, Field, NodeKind, RETAIN_NODE_CAP, Storage};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::parser::interface_test;
use ryo_parser::parser::types::SessionContext;
use ryo_parser::tree::errors::{ParseError, SiblingPosition};
use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::{
    BufferCapacity, FlatNode, LeafClass, NodeCount, ParsedTree, ParserSource,
};
use ryo_parser::tree::types_test as tree_types_test;
use ryo_parser::verification::errors::ContractError;
use ryo_parser::verification::schema::{
    DEEP_NESTING_DEPTH, SHALLOW_NESTING_DEPTH, STACK_PROBE_BYTES,
};
use ryo_parser::verification::types::ParserContractSamples;
use ryo_parser::walk::concepts::visitor::interface::VisitorServicePort;
use ryo_parser::walk::types::{Control, Interest};
use ryo_parser::walk::types_test as walk_types_test;
use std::thread::Builder as ThreadBuilder;

struct JsonTestParser;

struct JsonTestSession<'a, V> {
    storage: &'a mut Storage,
    validator: &'a V,
}

impl<'a, V> From<(&'a JsonTestParser, SessionContext<'a, Storage, V>)> for JsonTestSession<'a, V> {
    fn from((_parser, context): (&'a JsonTestParser, SessionContext<'a, Storage, V>)) -> Self {
        Self {
            storage: context.storage,
            validator: context.validator,
        }
    }
}

impl ParserServicePort for JsonTestParser {
    type Kind = NodeKind;
    type Field = Field;
    type Storage = Storage;
    type Extra = ();
    type Session<'a, V: FlatTreeValidatorServicePort + 'a> = JsonTestSession<'a, V>;

    fn storage(&self) -> Self::Storage {
        Storage::empty()
    }
}

impl<V: FlatTreeValidatorServicePort> ParserSessionServicePort<NodeKind, Field, ()>
    for JsonTestSession<'_, V>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
        let parsed = self.storage.parse_strict(source)?;
        self.validator
            .validate_flat_tree(parsed.tree, source)
            .map_err(ParseError::InvalidTree)?;
        Ok(parsed)
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

struct JsoncTestParser;

struct JsoncTestSession<'a, V> {
    storage: &'a mut Storage,
    validator: &'a V,
}

impl<'a, V> From<(&'a JsoncTestParser, SessionContext<'a, Storage, V>)>
    for JsoncTestSession<'a, V>
{
    fn from((_parser, context): (&'a JsoncTestParser, SessionContext<'a, Storage, V>)) -> Self {
        Self {
            storage: context.storage,
            validator: context.validator,
        }
    }
}

impl ParserServicePort for JsoncTestParser {
    type Kind = NodeKind;
    type Field = Field;
    type Storage = Storage;
    type Extra = ();
    type Session<'a, V: FlatTreeValidatorServicePort + 'a> = JsoncTestSession<'a, V>;

    fn storage(&self) -> Self::Storage {
        Storage::empty()
    }
}

impl<V: FlatTreeValidatorServicePort> ParserSessionServicePort<NodeKind, Field, ()>
    for JsoncTestSession<'_, V>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
        let parsed = self.storage.parse_jsonc(source)?;
        self.validator
            .validate_flat_tree(parsed.tree, source)
            .map_err(ParseError::InvalidTree)?;
        Ok(parsed)
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

fn parse_strict_validated<'a>(
    storage: &'a mut Storage,
    source: ParserSource<'a>,
) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
    let parsed = storage.parse_strict(source)?;
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .map_err(ParseError::InvalidTree)?;
    Ok(parsed)
}

fn parse_jsonc_validated<'a>(
    storage: &'a mut Storage,
    source: ParserSource<'a>,
) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
    let parsed = storage.parse_jsonc(source)?;
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .map_err(ParseError::InvalidTree)?;
    Ok(parsed)
}

fn run_contract_on_128k_stack<P>(
    parser: P,
    samples: &ParserContractSamples<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    std::thread::scope(|scope| {
        ThreadBuilder::new()
            .stack_size(STACK_PROBE_BYTES)
            .spawn_scoped(scope, || {
                interface_test::check_parser_invariants(&parser, samples)
            })
            .expect("spawn 128 KiB stack probe")
            .join()
            .expect("128 KiB stack probe must not panic")
    })
}

struct CountingVisitor {
    entered: usize,
    left: usize,
    leaves: usize,
}

impl VisitorServicePort<NodeKind, Field> for CountingVisitor {
    type Error = ();

    fn interest(&self, _kind: NodeKind) -> Interest {
        Interest::Visit
    }

    fn enter(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<NodeKind, Field>,
    ) -> Result<Control, Self::Error> {
        self.entered += 1_usize;
        Ok(Control::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _index: NodeIndex,
        _kind: NodeKind,
    ) -> Result<Control, Self::Error> {
        self.entered += 1_usize;
        Ok(Control::Descend)
    }

    fn visit_leaf(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<NodeKind, Field>,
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
        size_of::<FlatNode<NodeKind, Field>>(),
        16_usize,
        "FlatNode<NodeKind, Field> must stay exactly 16 bytes"
    );
    assert_eq!(size_of::<NodeKind>(), 1_usize);
    assert_eq!(size_of::<Field>(), 1_usize);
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
    let array_outcome = run_contract_on_128k_stack(JsonTestParser, &array_samples);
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
    let object_outcome = run_contract_on_128k_stack(JsonTestParser, &object_samples);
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
    let array_outcome = run_contract_on_128k_stack(JsoncTestParser, &array_samples);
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
    let object_outcome = run_contract_on_128k_stack(JsoncTestParser, &object_samples);
    assert_eq!(
        object_outcome,
        Ok(()),
        "JsoncParser must satisfy all contract invariants on nested objects"
    );
}

#[test]
fn strict_json_enforces_rfc_8259_whitespace() {
    let mut storage = Storage::empty();
    for ok in [
        "[ \t\r\n1]",
        " \t\r\n{\"a\"\t:\r\n1}\n ",
        "[\u{0020}\u{0009}\u{000A}\u{000D}true]",
    ] {
        let parsed = parse_strict_validated(&mut storage, ParserSource::from(ok))
            .expect("valid RFC 8259 whitespace must parse");
        assert_eq!(
            tree_types_test::validate_flat_tree(parsed.tree, ParserSource::from(ok)),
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
        let err = parse_strict_validated(&mut storage, ParserSource::from(bad));
        assert!(
            matches!(err, Err(ParseError::Syntax { .. })),
            "strict JSON must reject non-RFC 8259 whitespace: {bad:?}"
        );
    }
}

#[test]
fn escape_classification_and_sibling_positions() {
    let mut storage = Storage::empty();
    let sample = ParserSource::from("{\"plain\":\"abc\",\"esc\":\"a\\nb\",\"arr\":[1,2,3]}");
    {
        let parsed = parse_strict_validated(&mut storage, sample).expect("sample must parse");
        assert_eq!(NodeCount::from(parsed.tree.nodes.len()), NodeCount::from(14_usize));
        let nodes = parsed.tree.nodes;
        assert!(nodes.len() > 10_usize, "expected 14 flat nodes");
        assert_eq!(nodes[0].kind, NodeKind::JsonText);
        assert_eq!(nodes[0].sibling_position, SiblingPosition::Only);
        assert_eq!(nodes[1].kind, NodeKind::Object);
        assert_eq!(nodes[1].field, Field::Value);
        assert_eq!(nodes[2].kind, NodeKind::Member);
        assert_eq!(nodes[2].sibling_position, SiblingPosition::First);
        assert_eq!(nodes[3].kind, NodeKind::String);
        assert_eq!(nodes[3].kind.escape_state(), EscapeState::Plain);
        assert_eq!(nodes[3].field, Field::Name);
        assert_eq!(nodes[4].kind, NodeKind::String);
        assert_eq!(nodes[4].field, Field::Value);
        assert_eq!(nodes[5].kind, NodeKind::Member);
        assert_eq!(nodes[5].sibling_position, SiblingPosition::Middle);
        assert_eq!(nodes[7].kind, NodeKind::EscapedString);
        assert_eq!(nodes[7].kind.escape_state(), EscapeState::Escaped);
        assert_eq!(nodes[7].kind.leaf_class(), LeafClass::Leaf);
        assert_eq!(nodes[8].kind, NodeKind::Member);
        assert_eq!(nodes[8].sibling_position, SiblingPosition::Last);
        assert_eq!(nodes[10].kind, NodeKind::Array);
        assert_eq!(nodes[10].kind.leaf_class(), LeafClass::Branch);
        assert_eq!(u32::from(nodes[0].subtree_end), 14_u32);
    }
    storage.reset_storage();
    assert!(storage.retained_capacity() <= BufferCapacity::from(RETAIN_NODE_CAP));
}

#[test]
fn flat_preorder_walk_traverses_parsed_json_with_balanced_leaves() {
    let mut storage = Storage::empty();
    let source = ParserSource::from("{\"k\": [1, true, null, \"x\", {}]}");
    let parsed = parse_jsonc_validated(&mut storage, source).expect("valid jsonc");
    let mut visitor = CountingVisitor {
        entered: 0_usize,
        left: 0_usize,
        leaves: 0_usize,
    };
    assert_eq!(
        walk_types_test::walk_flat_tree(parsed.tree, &mut visitor),
        Ok(())
    );
    assert_eq!(visitor.entered, visitor.left, "balanced enter/leave calls");
    assert_eq!(
        visitor.entered + visitor.leaves,
        parsed.tree.nodes.len(),
        "every node visited once"
    );
}
