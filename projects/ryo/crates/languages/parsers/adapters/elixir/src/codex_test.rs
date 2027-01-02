//! Dedicated regression tests covering Codex audit findings NP-13..NP-15, NP-23, NP-28..NP-33,
//! and pre-return transient scratch shrinking for low peak RSS.

use crate::constants::{DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP, MAX_RETAINED_CAPACITY};
use crate::draft_arena::ElixirDraftArena;
use crate::parser_state::ElixirParserState;
use crate::schema::{ExDraftNodeId, ExTokPos};
use crate::{Field, NodeKind, Operator, ParseSummary, Storage};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{NODE_INDEX_ROOT, NodeIndex, SOURCE_OFFSET_ZERO};
use ryo_parser::tree::types::{BufferCapacity, FlatTree, ParsedTree, ParserSource, SourceSpan};

fn parse_validated<'a>(
    storage: &'a mut Storage,
    source: ParserSource<'a>,
) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
    let parsed = storage.parse(source)?;
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .map_err(ParseError::InvalidTree)?;
    let extra = parsed.extra;
    ReferenceFlatTreeValidator
        .validate_monotonic_spans(
            source,
            storage.comment_spans().iter().map(|comment| SourceSpan {
                start: comment.start,
                end: comment.end,
            }),
        )
        .map_err(ParseError::InvalidTree)?;
    let tree = storage.tree()?;
    Ok(ParsedTree { tree, extra })
}

fn parse_ok(storage: &mut Storage, src: &str) {
    let parsed = parse_validated(storage, ParserSource::from(src))
        .unwrap_or_else(|err| panic!("expected `{src}` to parse, got {err}"));
    assert!(!parsed.tree.nodes.is_empty());
}

fn assert_syntax_err(src: &str) {
    let mut storage = Storage::empty();
    let res = parse_validated(&mut storage, ParserSource::from(src));
    match res {
        Err(ParseError::Syntax { start, end, .. }) => {
            let start_u = usize::try_from(start).expect("start");
            let end_u = usize::try_from(end).expect("end");
            assert!(
                start_u <= end_u && end_u <= src.len(),
                "diagnostic span {start}..{end} out of bounds for `{src}`"
            );
            assert!(
                src.is_char_boundary(start_u) && src.is_char_boundary(end_u),
                "diagnostic span {start}..{end} must be UTF-8 boundaries for `{src}`"
            );
        }
        other => panic!("expected ParseError::Syntax for `{src}`, got {other:?}"),
    }
}

fn direct_children(tree: FlatTree<'_, NodeKind, Field>, parent: NodeIndex) -> Vec<NodeIndex> {
    let mut out = Vec::new();
    let parent_pos = usize::try_from(u32::from(parent)).expect("parent");
    let end = usize::try_from(u32::from(tree.nodes[parent_pos].subtree_end)).expect("end");
    let mut cur = parent_pos + 1_usize;
    while cur < end {
        out.push(NodeIndex::try_from(cur).expect("idx"));
        cur = usize::try_from(u32::from(tree.nodes[cur].subtree_end)).expect("next");
    }
    out
}

fn slice_node<'a>(tree: FlatTree<'_, NodeKind, Field>, idx: NodeIndex, src: &'a str) -> &'a str {
    let node = tree.nodes[usize::try_from(u32::from(idx)).expect("idx")];
    let lo = usize::try_from(u32::from(node.start)).expect("start");
    let hi = usize::try_from(u32::from(node.end)).expect("end");
    src.get(lo..hi).expect("valid utf8 slice")
}

fn node_op(storage: &Storage, idx: NodeIndex) -> Operator {
    let pos = usize::try_from(u32::from(idx)).expect("pos");
    storage.operators()[pos]
}

fn first_root_expr(storage: &Storage) -> NodeIndex {
    let kids = direct_children(storage.tree().expect("tree"), NODE_INDEX_ROOT);
    assert_eq!(kids.len(), 1_usize, "expected one root expression");
    kids[0]
}

fn assert_binary_op(
    storage: &Storage,
    idx: NodeIndex,
    expected_op: Operator,
) -> (NodeIndex, NodeIndex) {
    let tree = storage.tree().expect("tree");
    let node = tree.nodes[usize::try_from(u32::from(idx)).expect("idx")];
    assert_eq!(node.kind, NodeKind::BinaryOperator);
    assert_eq!(node_op(storage, idx), expected_op);
    let kids = direct_children(tree, idx);
    assert_eq!(
        kids.len(),
        2_usize,
        "binary operator {expected_op:?} must have 2 operands"
    );
    (kids[0], kids[1])
}

#[test]
fn np13_when_binds_tighter_than_generator_and_default_ops() {
    let mut storage = Storage::empty();

    // `for x when is_integer(x) <- xs, do: x` => `<-` wraps `when(x, is_integer(x))` and `xs`.
    let src = "for x when is_integer(x) <- xs, do: x";
    parse_ok(&mut storage, src);
    let tree = storage.tree().expect("tree");
    let root_kids = direct_children(tree, NODE_INDEX_ROOT);
    assert_eq!(root_kids.len(), 1_usize);
    let call_kids = direct_children(tree, root_kids[0]);
    let args = call_kids[1];
    assert_eq!(
        tree.nodes[usize::try_from(u32::from(args)).expect("args")].kind,
        NodeKind::Arguments
    );
    let arg_kids = direct_children(tree, args);
    assert_eq!(arg_kids.len(), 2_usize);
    let (gen_left, gen_right) = assert_binary_op(&storage, arg_kids[0], Operator::LeftArrow);
    let (when_left, when_right) = assert_binary_op(&storage, gen_left, Operator::When);
    assert_eq!(slice_node(tree, when_left, src), "x");
    assert_eq!(slice_node(tree, when_right, src), "is_integer(x)");
    assert_eq!(slice_node(tree, gen_right, src), "xs");

    // `a when b \\ c` => `\\(when(a, b), c)`.
    parse_ok(&mut storage, "a when b \\\\ c");
    let (def_left, _) = assert_binary_op(&storage, first_root_expr(&storage), Operator::Default);
    assert_ne!(
        assert_binary_op(&storage, def_left, Operator::When).0,
        NODE_INDEX_ROOT
    );

    // `a \\ b when c` => `\\(a, when(b, c))`.
    parse_ok(&mut storage, "a \\\\ b when c");
    let (_, def_right) = assert_binary_op(&storage, first_root_expr(&storage), Operator::Default);
    assert_ne!(
        assert_binary_op(&storage, def_right, Operator::When).0,
        NODE_INDEX_ROOT
    );

    // `a :: b when c` => `when(::(a, b), c)`.
    parse_ok(&mut storage, "a :: b when c");
    let (when_l, _) = assert_binary_op(&storage, first_root_expr(&storage), Operator::When);
    assert_ne!(
        assert_binary_op(&storage, when_l, Operator::DoubleColon).0,
        NODE_INDEX_ROOT
    );

    // `a | b :: c` => `::(|(a, b), c)`.
    parse_ok(&mut storage, "a | b :: c");
    let (dc_l, _) = assert_binary_op(&storage, first_root_expr(&storage), Operator::DoubleColon);
    assert_ne!(
        assert_binary_op(&storage, dc_l, Operator::Bar).0,
        NODE_INDEX_ROOT
    );

    // `a when b when c` => right-associative `when(a, when(b, c))`.
    parse_ok(&mut storage, "a when b when c");
    let (_, w_r) = assert_binary_op(&storage, first_root_expr(&storage), Operator::When);
    assert_ne!(
        assert_binary_op(&storage, w_r, Operator::When).0,
        NODE_INDEX_ROOT
    );

    // `a <- b <- c` => left-associative `<-(<-(a, b), c)`.
    parse_ok(&mut storage, "a <- b <- c");
    let (la_l, _) = assert_binary_op(&storage, first_root_expr(&storage), Operator::LeftArrow);
    assert_ne!(
        assert_binary_op(&storage, la_l, Operator::LeftArrow).0,
        NODE_INDEX_ROOT
    );

    // Guarded stab clauses and default args inside `fn` and `case`.
    parse_ok(&mut storage, "fn x \\\\ 1 -> x end");
    parse_ok(&mut storage, "fn (x \\\\ 1) when is_integer(x) -> x end");
    parse_ok(&mut storage, "case x do a when b <- c -> a end");
    parse_ok(
        &mut storage,
        "case x do {:ok, v} when v not in [1, 2] -> v end",
    );
    parse_ok(
        &mut storage,
        "def f(a :: integer \\\\ 1) when is_integer(a), do: a",
    );
    parse_ok(&mut storage, "@spec foo(x) :: y when x: integer");
    parse_ok(&mut storage, "@type t :: a | b");
}

#[test]
fn np14_anonymous_functions_require_stab_clauses() {
    for bad in [
        "fn end",
        "fn ; end",
        "fn x end",
        "fn (x) end",
        "fn 1 + 2 end",
    ] {
        assert_syntax_err(bad);
    }
    let mut storage = Storage::empty();
    for good in [
        "fn -> end",
        "fn -> 1 end",
        "fn x -> x end",
        "fn x -> x; y -> y end",
        "fn (a, b) when a > b -> a end",
    ] {
        parse_ok(&mut storage, good);
    }
}

#[test]
fn np15_adjacent_unseparated_expressions_are_rejected() {
    for bad in [
        "1 2",
        "(1 2)",
        "foo() 2",
        "foo 1 2",
        "a = 1 2",
        "if a do 1 2 end",
        "if a do 1 end 2",
        "fn -> 1 2 end",
        "case x do 1 -> :a 2 -> :b end",
        "fn 1 -> :a 2 -> :b end",
        "fn -> 1 -> 2 end",
        "\"#{1 2}\"",
        "defmodule A do def f do 1 end def g do 2 end end",
    ] {
        assert_syntax_err(bad);
    }
    let mut storage = Storage::empty();
    for good in [
        "1; 2",
        "1\n2",
        "(1; 2)",
        "case x do 1 -> :a; 2 -> :b end",
        "case x do 1 -> :a\n2 -> :b end",
        "fn 1 -> :a; 2 -> :b end",
        "fn 1 -> ; 2 -> :b end",
        "if a do 1 else 2 end",
        "\"#{1; 2}\"",
        "defmodule A do def f do 1 end; def g do 2 end end",
    ] {
        parse_ok(&mut storage, good);
    }
}

#[test]
fn np28_standalone_step_operator_is_rejected_and_range_step_accepted() {
    for bad in [
        "a // b",
        "1 // 2",
        "1 + 2 // 3",
        "1..10//2//3",
        "[1] ++ 1..10//2",
    ] {
        assert_syntax_err(bad);
    }
    let mut storage = Storage::empty();
    parse_ok(&mut storage, "1..10//2");
    let (range_a, _) = assert_binary_op(&storage, first_root_expr(&storage), Operator::Step);
    assert_ne!(
        assert_binary_op(&storage, range_a, Operator::Range).0,
        NODE_INDEX_ROOT
    );

    parse_ok(&mut storage, "1..10//2 + 1");
    let (range_b, step_b) = assert_binary_op(&storage, first_root_expr(&storage), Operator::Step);
    assert_ne!(
        assert_binary_op(&storage, range_b, Operator::Range).0,
        NODE_INDEX_ROOT
    );
    assert_ne!(
        assert_binary_op(&storage, step_b, Operator::Plus).0,
        NODE_INDEX_ROOT
    );

    for good in ["1..10//-1", "(1..10)//2", "1..10 + 1//2", "x in 1..10//2"] {
        parse_ok(&mut storage, good);
    }
}

#[test]
fn np29_positional_arguments_after_keyword_list_are_rejected() {
    for bad in [
        "foo(key: 1, 2)",
        "foo(1, key: 2, 3)",
        "foo(\"k\": 1, 2)",
        "foo key: 1, 2",
        "foo 1, key: 2, 3",
        "[key: 1, 2]",
        "[1, key: 2, 3]",
        "{key: 1, 2}",
        "%{a: 1, b => 2}",
    ] {
        assert_syntax_err(bad);
    }
    let mut storage = Storage::empty();
    for good in [
        "foo(1, key: 2, other: 3)",
        "foo([key: 1], 2)",
        "[1, key: 2]",
        "{1, key: 2}",
        "%{a => 1, b: 2}",
        "%{m | a: 1, b: 2}",
        "[h | a: 1, b: 2]",
        "for x <- xs, do: x",
    ] {
        parse_ok(&mut storage, good);
    }
}

#[test]
fn np30_unicode_identifier_predicates_match_elixir_spec() {
    for bad in ["Δ = 2", "Π = 3", "É = 1", "ǅ = 1", "ʰ = 1", "\u{0301} = 1"] {
        assert_syntax_err(bad);
    }
    let mut storage = Storage::empty();
    let combined = "x\u{0301} = 1";
    parse_ok(&mut storage, combined);
    let tree = storage.tree().expect("tree");
    let root_kids = direct_children(tree, NODE_INDEX_ROOT);
    let (lhs, _) = assert_binary_op(&storage, root_kids[0], Operator::Match);
    assert_eq!(slice_node(tree, lhs, combined), "x\u{0301}");
    for good in [
        "δ = 2",
        "é = 1",
        "日本語 = 1",
        "_Δ = 1",
        ":Δ",
        ":x\u{0301}",
        "[Δ: 1]",
        "[Fooé: 1]",
        "foo·bar = 1",
    ] {
        parse_ok(&mut storage, good);
    }
}

#[test]
fn np31_invalid_numeric_underscores_are_rejected() {
    for bad in [
        "1__2", "1_", "1_.0", "1.0_", "1.0__1", "1.0e_1", "1.0e1_", "1.0e1__0", "1.0e", "1.0e+",
        "0x_1", "0x1_", "0x1__2", "0o_7", "0o7_", "0b_1", "0b1_", "0b1__0",
    ] {
        assert_syntax_err(bad);
    }
    let mut storage = Storage::empty();
    for good in [
        "1_000_000",
        "1.0_1",
        "1.0e1_0",
        "1.0e-5",
        "1._0",
        "0x1a_2b",
        "0o7_5_5",
        "0b1010_0101",
    ] {
        parse_ok(&mut storage, good);
    }
}

#[test]
fn np32_invalid_string_and_char_escapes_rejected_while_sigils_preserved() {
    for bad in [
        "\"\\x\"",
        "\"\\x{41\"",
        "\"\\x{}\"",
        "\"\\x{110000}\"",
        "\"\\u12\"",
        "\"\\u{41\"",
        "\"\\u{}\"",
        "\"\\u{110000}\"",
        "\"\\u{D800}\"",
        "\"\\uD800\"",
        "\"\\u{1234567}\"",
        "?\\x",
        "?\\u12",
        "?\\u{41",
        "?\\u{110000}",
        "\"\"\"\n\\u12\n\"\"\"",
    ] {
        assert_syntax_err(bad);
    }
    let mut storage = Storage::empty();
    for good in [
        "\"\\x41\"",
        "\"\\x4\"",
        "\"\\x{41}\"",
        "\"\\u0041\"",
        "\"\\u{41}\"",
        "\"\\u{1F600}\"",
        "?\\u{1F600}",
        "?\\n",
        "~r/\\x/",
        "~r/\\u12/",
        "~r/\\u{41/",
        "~s/\\x/",
        "~s/\\u12/",
        "~S/\\x/",
    ] {
        parse_ok(&mut storage, good);
    }
}

#[test]
fn np33_draft_violations_report_concrete_bounds_errors_without_fabricated_nodes() {
    let mut draft = ElixirDraftArena::empty();
    let mut frames = Vec::new();
    let mut values = Vec::new();
    let mut state = ElixirParserState {
        src_len: SOURCE_OFFSET_ZERO,
        tokens: &[],
        matching_delim: &[],
        pos: ExTokPos::ZERO,
        draft: &mut draft,
        frames: &mut frames,
        values: &mut values,
    };
    let expected_err = ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
        index: 999_u32,
        len: 0_usize,
    });
    assert_eq!(state.draft_info(ExDraftNodeId(999_u32)), Err(expected_err));
    assert_eq!(
        state.set_field(ExDraftNodeId(999_u32), Field::Left),
        Err(expected_err)
    );
    assert_eq!(
        state.set_end(ExDraftNodeId(999_u32), SOURCE_OFFSET_ZERO),
        Err(expected_err)
    );
    assert_eq!(state.pop_value(), Err(ParseError::EmptyTree));
}

#[test]
fn np23_and_low_rss_transient_scratch_shrunk_before_returning_tree() {
    let mut huge = String::from("defmodule Huge do\n");
    for idx in 0_usize..2_500_usize {
        huge.push_str("  def f");
        huge.push_str(&idx.to_string());
        huge.push_str("(x), do: x + 1\n");
    }
    huge.push_str("end\n");

    let mut storage = Storage::empty();
    {
        let parsed = parse_validated(&mut storage, ParserSource::from(huge.as_str()))
            .expect("huge module parses");
        assert!(parsed.tree.nodes.len() > 10_000_usize);
    }
    // Transient draft & frames MUST already be cleared and shrink-capped BEFORE reset_storage()!
    assert!(
        usize::from(storage.draft_capacity()) <= DRAFT_RETAIN_CAP,
        "draft capacity {} must be <= DRAFT_RETAIN_CAP ({DRAFT_RETAIN_CAP}) before reset_storage",
        usize::from(storage.draft_capacity())
    );
    assert!(
        usize::from(storage.frames_capacity()) <= FRAMES_RETAIN_CAP,
        "frames capacity {} must be <= FRAMES_RETAIN_CAP ({FRAMES_RETAIN_CAP}) before reset_storage",
        usize::from(storage.frames_capacity())
    );

    // Deep nesting grows FlatTreeBuilder::frames; verify builder_frame_capacity is accounted & bounded.
    let deep = format!("{}1{}", "[".repeat(400_usize), "]".repeat(400_usize));
    parse_ok(&mut storage, &deep);
    assert!(
        usize::from(storage.builder_frame_capacity()) > 0_usize,
        "builder open-frame capacity must be observed after deep parse"
    );
    storage.reset_storage();
    assert!(
        usize::from(storage.builder_frame_capacity()) <= FRAMES_RETAIN_CAP,
        "builder frame capacity must shrink under FRAMES_RETAIN_CAP on reset"
    );
    assert!(
        storage.retained_capacity() <= BufferCapacity::from(MAX_RETAINED_CAPACITY),
        "total retained capacity including builder frames must stay within MAX_RETAINED_CAPACITY"
    );
}
