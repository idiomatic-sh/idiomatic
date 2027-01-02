//! Contract invariant proofs (128 KiB depth-250/1,000 probes), Go 1.24 grammar regressions,
//! O(D) delimiter scaling, Unicode/escape validation, and SWAR comment-scanner tests.

use crate::comments;
use crate::lexer;
use crate::{
    CommentSpan, Field, LexFlag, LexKind, MAX_RETAINED_CAPACITY, Mask, NodeKind, Operator,
    ParseSummary, Storage, Token, TokenMaskBits, WhitespacePresence,
};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::parser::interface_test;
use ryo_parser::parser::types::SessionContext;
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{BufferCapacity, FlatNode, ParsedTree, ParserSource};
use ryo_parser::verification::schema::{
    DEEP_NESTING_DEPTH, SHALLOW_NESTING_DEPTH, STACK_PROBE_BYTES,
};
use ryo_parser::verification::types::ParserContractSamples;
use std::thread::Builder as ThreadBuilder;

struct GoTestParser;

struct GoTestSession<'a, V> {
    storage: &'a mut Storage,
    validator: &'a V,
}

impl<'a, V> From<(&'a GoTestParser, SessionContext<'a, Storage, V>)> for GoTestSession<'a, V> {
    fn from((_parser, context): (&'a GoTestParser, SessionContext<'a, Storage, V>)) -> Self {
        Self {
            storage: context.storage,
            validator: context.validator,
        }
    }
}

impl ParserServicePort for GoTestParser {
    type Kind = NodeKind;
    type Field = Field;
    type Storage = Storage;
    type Extra = ParseSummary;
    type Session<'a, V: FlatTreeValidatorServicePort + 'a> = GoTestSession<'a, V>;

    fn storage(&self) -> Self::Storage {
        Storage::empty()
    }
}

impl<V: FlatTreeValidatorServicePort> ParserSessionServicePort<NodeKind, Field, ParseSummary>
    for GoTestSession<'_, V>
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
    let tree = storage.tree()?;
    Ok(ParsedTree { tree, extra })
}

fn build_nested_parens(depth: usize, closed: bool) -> String {
    let mut src = String::with_capacity(depth * 2_usize + 64_usize);
    src.push_str("package deep\nfunc f() int { return ");
    for _ in 0_usize..depth {
        src.push('(');
    }
    src.push('1');
    if closed {
        for _ in 0_usize..depth {
            src.push(')');
        }
        src.push_str(" }\n");
    }
    src
}

fn build_nested_brackets(depth: usize, closed: bool) -> String {
    let mut src = String::with_capacity(depth * 3_usize + 64_usize);
    src.push_str("package deep\nfunc f(a any) any { return ");
    for _ in 0_usize..depth {
        src.push_str("a[");
    }
    src.push('0');
    if closed {
        for _ in 0_usize..depth {
            src.push(']');
        }
        src.push_str(" }\n");
    }
    src
}

fn build_nested_blocks(depth: usize, closed: bool) -> String {
    let mut src = String::with_capacity(depth * 2_usize + 64_usize);
    src.push_str("package deep\nfunc f() ");
    for _ in 0_usize..depth {
        src.push('{');
    }
    src.push_str("x := 1; _ = x");
    if closed {
        for _ in 0_usize..depth {
            src.push('}');
        }
        src.push('\n');
    }
    src
}

fn build_nested_composite_literals(depth: usize, closed: bool) -> String {
    let mut src = String::with_capacity(depth * 4_usize + 64_usize);
    src.push_str("package deep\nvar v = T");
    for _ in 0_usize..depth {
        src.push('{');
    }
    src.push('1');
    if closed {
        for _ in 0_usize..depth {
            src.push('}');
        }
        src.push('\n');
    }
    src
}

fn build_huge_go_file(funcs: usize) -> String {
    let mut src = String::with_capacity(funcs * 48_usize + 32_usize);
    src.push_str("package huge\n");
    for idx in 0_usize..funcs {
        src.push_str("func f");
        src.push_str(&idx.to_string());
        src.push_str("(x int) int { return x + 1 }\n");
    }
    src
}

fn valid_corpus() -> [&'static str; 4] {
    [
        "package minimal\n",
        "\u{feff}package bom\nvar \u{03b1}\u{0662} = \"hello \\u03b1 \u{1f680}\"\n",
        r#"package p

import (
    . "math"
    _ "net/http/pprof"
    f "fmt"
)

type Alias[T any] = []T

type Constraint interface {
    ~int | ~int64 | ~string
    String() string
}

type Box[T Constraint, U any] struct {
    *f.Stringer
    Val T `json:"val"`
    a, b map[string]func(int, ...string) (ok bool, err error)
}

func (b *Box[T, U]) Get() (res T) {
    if x := []int{1, 2, 3}; len(x) > 0 {
        for i, v := range x {
            _ = i + v
        }
    } else if ok := true; ok {
        for i := 0; i < 10; i++ {
            if i == 5 {
                continue
            }
        }
    }
    switch v := any(b.Val).(type) {
    case int, int64:
        _ = v
    case nil:
    default:
    }
    ch := make(chan int, 1)
    select {
    case ch <- 1:
    case x, ok := <-ch:
        _ = x
        _ = ok
    case <-ch:
    default:
    }
    fn := func(x int) int { return x * 2 }
    _ = fn(int(1))
    _ = ([]byte)("abc")
    _ = (*int)(nil)
    _ = Box[int, string]{Val: 1}
    _ = [][]int{{1, 2}, {3, 4}}
    return b.Val
}
"#,
        r#"package edge

type S[A, B any] struct{}

func (S[A, B]) Method() {}

func f(combine map[[2]string]int, got struct{ E map[struct{}]int }, ptr any) {
    _ = combine[[2]string{"a", "b"}]
    _ = got.E[struct{}{}]
    _ = (*(*func())(ptr))()
    switch interface{}(ptr).(type) {
    case int:
    }
    switch func() { _ = ptr }(); ptr.(type) {
    case string:
    }
badloop:
    ;
    k := 0
    _ = k
}

type Arr [uintptr(0)]int
"#,
    ]
}

fn malformed_corpus() -> [&'static str; 8] {
    [
        "package main\nfunc ( {\n",
        "package main\nvar x = \"unterminated\n",
        "package main\nvar x = `unterminated",
        "package main\n/* unterminated",
        "package main\nvar x = 089\n",
        "package main\nfunc f() { x := 1 y := 2 }\n",
        "package main\nvar x = \"\\\u{00e9}\"\n",
        "package p\nvar x int\nimport \"fmt\"\n",
    ]
}

fn run_contract_with_nesting(
    deep_valid_250: &str,
    deep_valid_1000: &str,
    deep_unclosed_250: &str,
    deep_unclosed_1000: &str,
    huge: &str,
) {
    let valid_raw = valid_corpus();
    let valid_samples: Vec<ParserSource<'_>> = valid_raw
        .iter()
        .map(|&src| ParserSource::from(src))
        .collect();
    let malformed_raw = malformed_corpus();
    let malformed_samples: Vec<ParserSource<'_>> = malformed_raw
        .iter()
        .map(|&src| ParserSource::from(src))
        .collect();

    let samples = ParserContractSamples {
        valid_samples: valid_samples.as_slice(),
        malformed_samples: malformed_samples.as_slice(),
        deep_valid_250: ParserSource::from(deep_valid_250),
        deep_valid_1000: ParserSource::from(deep_valid_1000),
        deep_unclosed_250: ParserSource::from(deep_unclosed_250),
        deep_unclosed_1000: ParserSource::from(deep_unclosed_1000),
        huge_valid_sample: ParserSource::from(huge),
        small_valid_sample: ParserSource::from("package small\n"),
        max_retained_capacity: BufferCapacity::from(MAX_RETAINED_CAPACITY),
    };
    let outcome = std::thread::scope(|scope| {
        ThreadBuilder::new()
            .stack_size(STACK_PROBE_BYTES)
            .spawn_scoped(scope, || {
                interface_test::check_parser_invariants(&GoTestParser, &samples)
            })
            .expect("spawn 128 KiB stack probe")
            .join()
            .expect("128 KiB stack probe must not panic")
    });
    assert_eq!(
        outcome,
        Ok(()),
        "GoParser must satisfy every ryo_parser contract invariant on 128 KiB stack probes"
    );
}

#[test]
fn satisfies_parser_contract_invariants_across_all_nesting_forms() {
    assert_eq!(size_of::<FlatNode<NodeKind, Field>>(), 16_usize);
    assert_eq!(NodeKind::COUNT, 106_usize);
    assert_eq!(Field::COUNT, 36_usize);
    assert_eq!(NodeKind::Identifier.is_leaf(), LexFlag::Yes);
    assert_eq!(NodeKind::SourceFile.is_leaf(), LexFlag::No);
    assert_eq!(LexKind::Add.to_token_kind(), Operator::Token(Token::Add));
    let mut toks = Vec::new();
    let _summary = lexer::lex_go(
        ParserSource::from("package p\nvar s = \"a\\nb\"\n"),
        &mut toks,
    )
    .expect("lex escaped string");
    let escaped_tok = toks
        .iter()
        .find(|tok| tok.kind == LexKind::StringLit)
        .expect("string literal token");
    assert_eq!(escaped_tok.is_escaped_string(), LexFlag::Yes);
    assert!(escaped_tok.span().end > escaped_tok.span().start);
    let huge = build_huge_go_file(900_usize);

    run_contract_with_nesting(
        &build_nested_parens(SHALLOW_NESTING_DEPTH, true),
        &build_nested_parens(DEEP_NESTING_DEPTH, true),
        &build_nested_parens(SHALLOW_NESTING_DEPTH, false),
        &build_nested_parens(DEEP_NESTING_DEPTH, false),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_brackets(SHALLOW_NESTING_DEPTH, true),
        &build_nested_brackets(DEEP_NESTING_DEPTH, true),
        &build_nested_brackets(SHALLOW_NESTING_DEPTH, false),
        &build_nested_brackets(DEEP_NESTING_DEPTH, false),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_blocks(SHALLOW_NESTING_DEPTH, true),
        &build_nested_blocks(DEEP_NESTING_DEPTH, true),
        &build_nested_blocks(SHALLOW_NESTING_DEPTH, false),
        &build_nested_blocks(DEEP_NESTING_DEPTH, false),
        &huge,
    );
    run_contract_with_nesting(
        &build_nested_composite_literals(SHALLOW_NESTING_DEPTH, true),
        &build_nested_composite_literals(DEEP_NESTING_DEPTH, true),
        &build_nested_composite_literals(SHALLOW_NESTING_DEPTH, false),
        &build_nested_composite_literals(DEEP_NESTING_DEPTH, false),
        &huge,
    );
}

#[test]
fn r6_16_delimiter_lookahead_scales_linearly_with_nesting_depth() {
    let measure = |src: &str| -> usize {
        let mut storage = Storage::empty();
        {
            let _parsed = parse_validated(&mut storage, ParserSource::from(src))
                .expect("nested Go source must parse");
        }
        storage.last_lookahead_steps.0
    };

    let parens_250 = measure(&build_nested_parens(SHALLOW_NESTING_DEPTH, true));
    let parens_1000 = measure(&build_nested_parens(DEEP_NESTING_DEPTH, true));
    assert!(
        parens_1000 <= parens_250.saturating_mul(5_usize),
        "nested parens lookahead must scale O(D), got D=250 -> {parens_250}, D=1000 -> {parens_1000}"
    );

    let brackets_250 = measure(&build_nested_brackets(SHALLOW_NESTING_DEPTH, true));
    let brackets_1000 = measure(&build_nested_brackets(DEEP_NESTING_DEPTH, true));
    assert!(
        brackets_1000 <= brackets_250.saturating_mul(5_usize),
        "nested brackets lookahead must scale O(D), got D=250 -> {brackets_250}, D=1000 -> {brackets_1000}"
    );
}

#[test]
fn r6_17_enforces_strict_go_source_file_grammar() {
    let mut storage = Storage::empty();
    for valid in [
        "package p\n",
        "package p;",
        "package p\nimport \"fmt\"\nimport \"os\"\nvar x = 1\nfunc f() {}\n",
        "package p; import \"fmt\"; var x = 1; func f() {}",
    ] {
        let parsed = parse_validated(&mut storage, ParserSource::from(valid))
            .expect("valid Go SourceFile must parse");
        assert!(parsed.tree.nodes.len() >= 2_usize);
    }

    for invalid in [
        "",
        "// comment only\n",
        "var x = 1\n",
        "import \"fmt\"\n",
        "package p\npackage q\n",
        "package p\nvar x int\nimport \"fmt\"\n",
        "package p\nfunc f() {}\nimport \"fmt\"\n",
        "package p\n;\n",
        ";package p\n",
    ] {
        assert!(
            matches!(
                parse_validated(&mut storage, ParserSource::from(invalid)),
                Err(ParseError::Syntax { .. })
            ),
            "expected Syntax error for {invalid:?}"
        );
    }
}

fn find_single_field(
    nodes: &[FlatNode<NodeKind, Field>],
    parent_idx: usize,
    field: Field,
) -> Option<usize> {
    let end = usize::try_from(u32::from(nodes[parent_idx].subtree_end)).expect("end");
    let mut pos = parent_idx + 1_usize;
    let mut found = None;
    while pos < end {
        let cnode = nodes[pos];
        if cnode.field == field {
            assert!(found.is_none(), "expected unique field {field:?}");
            found = Some(pos);
        }
        pos = usize::try_from(u32::from(cnode.subtree_end)).expect("next");
    }
    found
}

#[test]
fn r6_18_disambiguates_indexed_calls_and_generic_type_arguments() {
    let src = "package p

func f[T, U any](x T) {}
func g[T any](x T) {}

func run(fs []func(), i int, x int) {
    fs[0|1]()
    fs[i]()
    f[int, string](x)
    g[[]int](nil)
}
";
    let mut storage = Storage::empty();
    let parsed = parse_validated(&mut storage, ParserSource::from(src))
        .expect("indexed and generic calls must parse");
    let nodes = parsed.tree.nodes;
    let calls: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|&(_idx, node)| node.kind == NodeKind::CallExpression)
        .map(|(idx, _node)| idx)
        .collect();
    assert_eq!(calls.len(), 4_usize);

    // 1. fs[0|1]() -> CallExpression { function: IndexExpression { index: BinaryExpression } }
    assert_eq!(
        find_single_field(nodes, calls[0], Field::TypeArguments),
        None
    );
    let fn_bit_or = find_single_field(nodes, calls[0], Field::Function).expect("fn");
    assert_eq!(nodes[fn_bit_or].kind, NodeKind::IndexExpression);
    let idx_bit_or = find_single_field(nodes, fn_bit_or, Field::Index).expect("idx");
    assert_eq!(nodes[idx_bit_or].kind, NodeKind::BinaryExpression);

    // 2. fs[i]() -> CallExpression { function: IndexExpression { operand: fs, index: Identifier(i) } }
    assert_eq!(
        find_single_field(nodes, calls[1], Field::TypeArguments),
        None
    );
    let fn_idx = find_single_field(nodes, calls[1], Field::Function).expect("fn");
    assert_eq!(nodes[fn_idx].kind, NodeKind::IndexExpression);
    let idx_i = find_single_field(nodes, fn_idx, Field::Index).expect("idx");
    assert_eq!(nodes[idx_i].kind, NodeKind::Identifier);

    // 3. f[int, string](x) and 4. g[[]int](nil) -> CallExpression with TypeArguments
    let targs_multi = find_single_field(nodes, calls[2], Field::TypeArguments).expect("targs");
    assert_eq!(nodes[targs_multi].kind, NodeKind::TypeArguments);
    let targs_slice = find_single_field(nodes, calls[3], Field::TypeArguments).expect("targs");
    assert_eq!(nodes[targs_slice].kind, NodeKind::TypeArguments);
}

#[test]
fn r6_19_validates_go_unicode_ident_categories_escapes_and_utf8_error_spans() {
    let mut storage = Storage::empty();
    for valid in [
        "package p\nvar \u{03b1}\u{0662} = 1\n",
        "package p\nvar \u{4e2d}\u{6587} = 1\n",
        "package p\nvar s = \"\\377\\ud7ff\\ue000\\U0010FFFF\"\n",
        "package p\nvar r = '\\377'\n",
    ] {
        let parsed = parse_validated(&mut storage, ParserSource::from(valid))
            .expect("valid Unicode/escape Go source must parse");
        assert!(parsed.tree.nodes.len() > 3_usize);
    }

    for invalid in [
        "package p\nvar x\u{00b2} = 2\n",
        "package p\nvar \u{2160} = 1\n",
        "package p\nvar x\u{2160} = 1\n",
        "package p\nvar \u{0662} = 1\n",
        "package p\nvar x = \"\\777\"\n",
        "package p\nvar x = \"\\400\"\n",
        "package p\nvar x = \"\\ud800\"\n",
        "package p\nvar x = \"\\udfff\"\n",
        "package p\nvar x = \"\\U00110000\"\n",
        "package p\nvar r = '\\400'\n",
        "package p\nvar r = '\\ud800'\n",
    ] {
        assert!(
            matches!(
                parse_validated(&mut storage, ParserSource::from(invalid)),
                Err(ParseError::Syntax { .. })
            ),
            "expected Syntax error for {invalid:?}"
        );
    }

    for bad in [
        "package p\nvar x = \"\\\u{00e9}\"\n",
        "package p\nvar x = \"\\x\u{00e9}\"\n",
        "package p\nvar x = 'a\u{00e9}'\n",
    ] {
        let Err(ParseError::Syntax { start, end, .. }) = parse_validated(&mut storage, ParserSource::from(bad))
        else {
            panic!("expected syntax error for {bad:?}");
        };
        let start_idx = usize::try_from(start).expect("start fits usize");
        let end_idx = usize::try_from(end).expect("end fits usize");
        assert!(bad.is_char_boundary(start_idx));
        assert!(bad.is_char_boundary(end_idx));
        assert!(end_idx > start_idx);
    }
}

#[test]
fn scanner_and_lexer_cover_bom_comments_and_all_go_tokens() {
    let sample = concat!(
        "\u{feff}package p\r\n",
        "// leading line comment\r\n",
        "/* block /* still same block */\r\n",
        "const (\r\n",
        "    raw = `// not a comment\r\n/* also not a comment */\r\n\"quotes\"`\r\n",
        "    escaped = \"hello \\\"// not a comment\\\" \\\\\"\r\n",
        "    runeSlash = '/'\r\n",
        "    runeQuote = '\\''\r\n",
        ")\r\n",
        "var a = 1 // trailing eof comment",
    );
    let mut comments_out: Vec<CommentSpan> = Vec::new();
    comments::collect_comments_into(ParserSource::from(sample), &mut comments_out);
    assert_eq!(comments_out.len(), 3_usize);
    assert_eq!(
        sample.get(
            usize::try_from(u32::from(comments_out[0].body.start)).expect("start")
                ..usize::try_from(u32::from(comments_out[0].body.end)).expect("end")
        ),
        Some(" leading line comment")
    );
    assert_eq!(
        sample.get(
            usize::try_from(u32::from(comments_out[1].body.start)).expect("start")
                ..usize::try_from(u32::from(comments_out[1].body.end)).expect("end")
        ),
        Some(" block /* still same block ")
    );
    assert_eq!(
        sample.get(
            usize::try_from(u32::from(comments_out[2].body.start)).expect("start")
                ..usize::try_from(u32::from(comments_out[2].body.end)).expect("end")
        ),
        Some(" trailing eof comment")
    );

    let mut toks = Vec::new();
    let summary = lexer::lex_go(ParserSource::from(sample), &mut toks).expect("lex valid Go");
    assert_eq!(summary.bom_len, SourceOffset::from(3_u32));
    assert_eq!(summary.whitespace, WhitespacePresence::Present);
    assert_eq!(
        Mask::from_bits(TokenMaskBits(u128::from(summary.tokens))),
        summary.tokens
    );
    assert_eq!(summary.tokens.contains(Token::Comment), LexFlag::Yes);
    assert_eq!(summary.tokens.contains(Token::Backtick), LexFlag::Yes);
    assert_eq!(summary.tokens.contains(Token::DoubleQuote), LexFlag::Yes);

    let all_tokens_go = r#"package all

import "fmt"

type Signed interface {
    ~int | ~int64
}

type S struct {
    A int
}

const C = 1

func demo[T Signed](ch chan<- T, rx <-chan T, items ...T) int {
    var total int = 0;
    total += 1
    total -= 1
    total *= 2
    total /= 1
    total %= 5
    total &= 7
    total |= 1
    total ^= 2
    total <<= 1
    total >>= 1
    total &^= 1
    total++
    total--
    x := (total + 1 - 1) * 2 / 1 % 3
    y := (x & 1) | (x ^ 2) | (x &^ 3) | (x << 1) | (x >> 1)
    ok := (x == y) && (x != 0) || !(x < y) && (x <= y) && (x > 0) && (x >= 0)
    m := map[string]int{"k": 1}
    arr := []int{1, 2}
    _ = arr[0]
    if ok {
        go func() {
            defer fmt.Println(m["k"])
            ch <- items[0]
        }()
    } else {
        select {
        case v := <-rx:
            _ = v
        default:
        }
    }
    for i := 0; i < 2; i++ {
        if i == 0 {
            continue
        }
        break
    }
    for range items {
    }
    switch x {
    case 0:
        fallthrough
    default:
        goto done
    }
done:
    /* block */
    // line
    _ = `raw`
    return y
}
"#;
    let all_summary =
        lexer::lex_go(ParserSource::from(all_tokens_go), &mut toks).expect("lex all tokens");
    for tok in Token::ALL {
        assert_eq!(
            all_summary.tokens.contains(tok),
            LexFlag::Yes,
            "missing token bit for {tok:?}"
        );
    }

    let mut storage = Storage::empty();
    {
        let parsed = parse_validated(&mut storage, ParserSource::from(all_tokens_go))
            .expect("parse all tokens Go");
        assert!(parsed.tree.nodes.len() > 50_usize);
    }
    assert_eq!(
        storage.parents().len(),
        storage.tree().expect("tree").nodes.len()
    );
    assert_eq!(storage.operators().len(), storage.parents().len());
    storage.reset_storage();
    assert!(storage.retained_capacity() <= BufferCapacity::from(MAX_RETAINED_CAPACITY));
}
