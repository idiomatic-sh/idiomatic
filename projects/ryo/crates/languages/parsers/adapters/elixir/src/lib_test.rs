//! Comprehensive contract, 128 KiB deep-stack, BOM, malformed-input, and flat-walk tests.

use crate::{
    Field, LexFlag, Lookup, MAX_RETAINED_CAPACITY, NodeKind, Operator, ParseSummary, Storage,
    Token, WhitespacePresence, leaf_token_for_node,
};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::parser::interface_test;
use ryo_parser::parser::types::SessionContext;
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NodeIndex, SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::{
    BufferCapacity, FlatNode, LeafClass, NodeCount, ParsedTree, ParserSource, SourceSpan,
};
use ryo_parser::verification::schema::{
    DEEP_NESTING_DEPTH, SHALLOW_NESTING_DEPTH, STACK_PROBE_BYTES,
};
use ryo_parser::verification::types::ParserContractSamples;
use ryo_parser::walk::concepts::visitor::interface::VisitorServicePort;
use ryo_parser::walk::types::{Control, Interest};
use ryo_parser::walk::types_test as walk_types_test;
use std::thread::Builder as ThreadBuilder;

struct ElixirTestParser;

struct ElixirTestSession<'a, V> {
    storage: &'a mut Storage,
    validator: &'a V,
}

impl<'a, V> From<(&'a ElixirTestParser, SessionContext<'a, Storage, V>)>
    for ElixirTestSession<'a, V>
{
    fn from((_parser, context): (&'a ElixirTestParser, SessionContext<'a, Storage, V>)) -> Self {
        Self {
            storage: context.storage,
            validator: context.validator,
        }
    }
}

impl ParserServicePort for ElixirTestParser {
    type Kind = NodeKind;
    type Field = Field;
    type Storage = Storage;
    type Extra = ParseSummary;
    type Session<'a, V: FlatTreeValidatorServicePort + 'a> = ElixirTestSession<'a, V>;

    fn storage(&self) -> Self::Storage {
        Storage::empty()
    }
}

impl<V: FlatTreeValidatorServicePort> ParserSessionServicePort<NodeKind, Field, ParseSummary>
    for ElixirTestSession<'_, V>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
        let parsed = self.storage.parse(source)?;
        if let Err(inv) = self.validator.validate_flat_tree(parsed.tree, source) {
            self.storage.reset_storage();
            return Err(ParseError::InvalidTree(inv));
        }
        let extra = parsed.extra;
        if let Err(inv) = self.validator.validate_monotonic_spans(
            source,
            self.storage.comment_spans().iter().map(|comment| SourceSpan {
                start: comment.start,
                end: comment.end,
            }),
        ) {
            self.storage.reset_storage();
            return Err(ParseError::InvalidTree(inv));
        }
        let tree = self.storage.tree()?;
        Ok(ParsedTree { tree, extra })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

fn parse_validated<'a>(
    storage: &'a mut Storage,
    source: ParserSource<'a>,
) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
    let parsed = storage.parse(source)?;
    if let Err(inv) = ReferenceFlatTreeValidator.validate_flat_tree(parsed.tree, source) {
        storage.reset_storage();
        return Err(ParseError::InvalidTree(inv));
    }
    let extra = parsed.extra;
    if let Err(inv) = ReferenceFlatTreeValidator.validate_monotonic_spans(
        source,
        storage.comment_spans().iter().map(|comment| SourceSpan {
            start: comment.start,
            end: comment.end,
        }),
    ) {
        storage.reset_storage();
        return Err(ParseError::InvalidTree(inv));
    }
    let tree = storage.tree()?;
    Ok(ParsedTree { tree, extra })
}

fn nested_lists(depth: usize) -> String {
    format!("{}1{}", "[".repeat(depth), "]".repeat(depth))
}

fn nested_tuples(depth: usize) -> String {
    format!("{}1{}", "{".repeat(depth), "}".repeat(depth))
}

fn nested_maps(depth: usize) -> String {
    format!("{}1{}", "%{a: ".repeat(depth), "}".repeat(depth))
}

fn nested_parens(depth: usize) -> String {
    format!("{}1{}", "(".repeat(depth), ")".repeat(depth))
}

fn deep_pipes(depth: usize) -> String {
    let mut out = String::with_capacity(depth * 8_usize + 1_usize);
    out.push('x');
    for _ in 0_usize..depth {
        out.push_str(" |> f()");
    }
    out
}

fn nested_do_blocks(depth: usize) -> String {
    let mut out = String::with_capacity(depth * 12_usize + 2_usize);
    for _ in 0_usize..depth {
        out.push_str("if a do\n");
    }
    out.push_str("1\n");
    for _ in 0_usize..depth {
        out.push_str("end\n");
    }
    out
}

fn huge_elixir_module(count: usize) -> String {
    let mut out = String::with_capacity(count * 32_usize + 32_usize);
    out.push_str("defmodule Huge do\n");
    for idx in 0_usize..count {
        out.push_str("  # comment line\n");
        out.push_str("  def f");
        out.push_str(&idx.to_string());
        out.push_str("(x), do: x + 1\n");
    }
    out.push_str("end\n");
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
    assert_eq!(size_of::<Operator>(), 1_usize);
    assert_eq!(size_of::<Token>(), 1_usize);
    assert_eq!(Field::COUNT, 10_usize);
    assert_eq!(u16::from(Field::Value), 9_u16);
    assert_eq!(<&str>::from(Operator::Pipe.spelling()), "|>");
    assert_eq!(Operator::Pipe.token_kind(), Lookup::Present(Token::OpPipe));
    assert_eq!(
        leaf_token_for_node(NodeKind::Identifier),
        Lookup::Present(Token::IdentifierLex)
    );
}

#[test]
fn elixir_passes_contract_invariants_across_all_nesting_shapes() {
    let valid = [
        ParserSource::from(""),
        ParserSource::from("1 + 2"),
        ParserSource::from(
            "defmodule Demo do\n  @moduledoc \"héllo 🚀 #{1 + 2}\"\n  def add(a, b \\\\ 0) when is_integer(a), do: a + b\nend\n",
        ),
        ParserSource::from(
            "case x do\n  {:ok, v} when v not in [1, 2] -> %{k: v, \"q\": ~r/abc/iu}\n  _ -> :err\nend\n",
        ),
        ParserSource::from("fn (a, b) -> a |> b.() end"),
        ParserSource::from("%My.Struct{a: <<1, 2::binary>>, b: ?\\u{1F600}}"),
        ParserSource::from("alias Foo.Bar.{Baz, Qux}\n\"\"\"\n  heredoc\n  \"\"\"\n"),
    ];
    let malformed = [
        ParserSource::from("def foo(a, b\n"),
        ParserSource::from("x = \"hello"),
        ParserSource::from("x = \"\"\"\nhello\n"),
        ParserSource::from("x = ~r/abc"),
        ParserSource::from("defmodule A do\n  def f do\n    1\n"),
        ParserSource::from("end\n"),
        ParserSource::from("x = 0x\n"),
        ParserSource::from("x = ?"),
        ParserSource::from("a.\n"),
    ];
    let huge = huge_elixir_module(2_500_usize);
    let max_cap = BufferCapacity::from(MAX_RETAINED_CAPACITY);

    let shape_cases = [
        (
            "lists",
            nested_lists(SHALLOW_NESTING_DEPTH),
            nested_lists(DEEP_NESTING_DEPTH),
            "[".repeat(SHALLOW_NESTING_DEPTH),
            "[".repeat(DEEP_NESTING_DEPTH),
        ),
        (
            "tuples",
            nested_tuples(SHALLOW_NESTING_DEPTH),
            nested_tuples(DEEP_NESTING_DEPTH),
            "{".repeat(SHALLOW_NESTING_DEPTH),
            "{".repeat(DEEP_NESTING_DEPTH),
        ),
        (
            "maps",
            nested_maps(SHALLOW_NESTING_DEPTH),
            nested_maps(DEEP_NESTING_DEPTH),
            "%{a: ".repeat(SHALLOW_NESTING_DEPTH),
            "%{a: ".repeat(DEEP_NESTING_DEPTH),
        ),
        (
            "parens",
            nested_parens(SHALLOW_NESTING_DEPTH),
            nested_parens(DEEP_NESTING_DEPTH),
            "(".repeat(SHALLOW_NESTING_DEPTH),
            "(".repeat(DEEP_NESTING_DEPTH),
        ),
        (
            "pipes_and_do",
            deep_pipes(SHALLOW_NESTING_DEPTH),
            deep_pipes(DEEP_NESTING_DEPTH),
            "if a do\n".repeat(SHALLOW_NESTING_DEPTH),
            "if a do\n".repeat(DEEP_NESTING_DEPTH),
        ),
        (
            "do_blocks_and_interp",
            nested_do_blocks(SHALLOW_NESTING_DEPTH),
            nested_do_blocks(DEEP_NESTING_DEPTH),
            "\"#{".repeat(SHALLOW_NESTING_DEPTH),
            "\"#{".repeat(DEEP_NESTING_DEPTH),
        ),
    ];

    for (label, d250, d1000, u250, u1000) in shape_cases {
        let samples = ParserContractSamples {
            valid_samples: &valid,
            malformed_samples: &malformed,
            deep_valid_250: ParserSource::from(d250.as_str()),
            deep_valid_1000: ParserSource::from(d1000.as_str()),
            deep_unclosed_250: ParserSource::from(u250.as_str()),
            deep_unclosed_1000: ParserSource::from(u1000.as_str()),
            huge_valid_sample: ParserSource::from(huge.as_str()),
            small_valid_sample: ParserSource::from("defmodule A do end\n"),
            max_retained_capacity: max_cap,
        };
        let outcome = std::thread::scope(|scope| {
            ThreadBuilder::new()
                .stack_size(STACK_PROBE_BYTES)
                .spawn_scoped(scope, || {
                    interface_test::check_parser_invariants(&ElixirTestParser, &samples)
                })
                .expect("spawn 128 KiB stack probe")
                .join()
                .expect("128 KiB stack probe must not panic")
        });
        assert_eq!(
            outcome,
            Ok(()),
            "ElixirParser must satisfy all contract invariants on {label}"
        );
    }
}

#[test]
fn bom_whitespace_comments_and_operators_preserve_exact_spans() {
    let mut storage = Storage::empty();
    assert_eq!(
        storage.retained_capacity(),
        BufferCapacity::from(0_usize),
        "fresh storage must allocate zero heap capacity"
    );

    let src = "\u{feff}# header\nx = 1 + 2\n";
    {
        let parsed = parse_validated(&mut storage, ParserSource::from(src))
            .expect("BOM-prefixed Elixir file parses");
        assert_eq!(parsed.extra.bom_len, SourceOffset::from(3_u32));
        assert_eq!(parsed.extra.whitespace, WhitespacePresence::Present);
        assert_eq!(parsed.extra.tokens.contains(Token::Comment), LexFlag::Yes);
        assert_eq!(parsed.extra.tokens.contains(Token::OpPlus), LexFlag::Yes);
        let root = parsed.tree.nodes[0];
        assert_eq!(root.kind, NodeKind::Source);
        assert_eq!(root.start, SOURCE_OFFSET_ZERO);
        assert_eq!(
            u32::from(root.end),
            u32::try_from(src.len()).expect("len fits u32")
        );
    }
    assert_eq!(storage.comment_spans().len(), 1_usize);
    let cmt = storage.comment_spans()[0];
    let cmt_start = usize::try_from(u32::from(cmt.start)).expect("start");
    let cmt_end = usize::try_from(u32::from(cmt.end)).expect("end");
    assert_eq!(src.get(cmt_start..cmt_end), Some("# header"));
    assert!(storage.operators().contains(&Operator::Match));
    assert!(storage.operators().contains(&Operator::Plus));

    storage.reset_storage();
    assert!(storage.retained_capacity() <= BufferCapacity::from(MAX_RETAINED_CAPACITY));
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
        node: FlatNode<NodeKind, Field>,
    ) -> Result<(), Self::Error> {
        assert!(
            node.kind.leaf_class() == LeafClass::Leaf
                || node.kind == NodeKind::Source
                || node.kind == NodeKind::List
                || node.kind == NodeKind::Tuple
                || node.kind == NodeKind::Map
                || node.kind == NodeKind::DoBlock
                || node.kind == NodeKind::Arguments,
            "unexpected empty branch leaf: {:?}",
            node.kind
        );
        self.leaves += 1_usize;
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {
        self.left += 1_usize;
    }
}

#[test]
fn flat_preorder_walk_traverses_parsed_elixir_with_balanced_leaves() {
    let mut storage = Storage::empty();
    let source = ParserSource::from("defmodule M do\n  def f(x), do: [x, %{a: 1}, {}]\nend\n");
    let parsed = parse_validated(&mut storage, source).expect("valid elixir");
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
    assert!(NodeCount::from(parsed.tree.nodes.len()) > NodeCount::from(10_usize));
}
