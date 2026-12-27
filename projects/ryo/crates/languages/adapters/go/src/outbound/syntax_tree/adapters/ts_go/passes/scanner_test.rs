//! Equivalence proofs verifying the single-pass Go byte scanner matches `tree-sitter-go` identically.

use super::super::super::constants::BOM;

/// Line comment prefix in Go source text.
const LINE_COMMENT_PREFIX: &str = "//";
/// Block comment opening delimiter in Go source text.
const BLOCK_COMMENT_OPEN: &str = "/*";
/// Block comment closing delimiter in Go source text.
const BLOCK_COMMENT_CLOSE: &str = "*/";
use super::super::super::schemas;
use super::super::super::types::{GoGrammarTables, MappedToken, SourceText};
use super::{collect_comments_into, collect_token_kinds};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Offset};
use strum::IntoEnumIterator as _;
use tree_sitter::{Node as TsNode, Parser};

/// Reference tree-sitter comment collector used strictly inside unit equivalence tests.
fn ts_collect_comments(
    root: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    tables: &GoGrammarTables,
) -> Vec<RawComment> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    let comment_id = tables.comment_kind_id.0;
    loop {
        let node = cursor.node();
        if node.kind_id() == comment_id {
            let span = schemas::node_span(node, bom);
            let body = ts_comment_body_span(node, source, bom, span);
            out.push(RawComment { span, body });
        } else if cursor.goto_first_child() {
            continue;
        } else {
            // Leaf non-comment node.
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

/// Reference tree-sitter comment body trimmer used strictly inside unit equivalence tests.
fn ts_comment_body_span(
    node: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    span: ByteSpan,
) -> ByteSpan {
    let shift = u32::from(bom);
    let start = node.start_byte();
    let end = node.end_byte();
    let Some(raw) = source.0.get(start..end) else {
        return span;
    };
    if raw.starts_with(LINE_COMMENT_PREFIX) {
        let trimmed_end = if raw.ends_with('\r') {
            end.saturating_sub(1_usize)
        } else {
            end
        };
        let body_start = u32::try_from(start.saturating_add(LINE_COMMENT_PREFIX.len()))
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        let body_end = u32::try_from(trimmed_end)
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        ByteSpan {
            start: Offset::from(body_start),
            end: Offset::from(body_end.max(body_start)),
        }
    } else if raw.starts_with(BLOCK_COMMENT_OPEN)
        && raw.ends_with(BLOCK_COMMENT_CLOSE)
        && raw.len() >= BLOCK_COMMENT_OPEN.len() + BLOCK_COMMENT_CLOSE.len()
    {
        let body_start = u32::try_from(start.saturating_add(BLOCK_COMMENT_OPEN.len()))
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        let body_end = u32::try_from(end.saturating_sub(BLOCK_COMMENT_CLOSE.len()))
            .unwrap_or(u32::MAX)
            .saturating_add(shift);
        ByteSpan {
            start: Offset::from(body_start),
            end: Offset::from(body_end.max(body_start)),
        }
    } else {
        span
    }
}

/// Reference tree-sitter token-kind collector used strictly inside unit equivalence tests.
fn ts_collect_token_kinds(
    root: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
) -> KindMask {
    let mut mask = KindMask::EMPTY;
    if source
        .0
        .bytes()
        .any(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    let mut cursor = root.walk();
    let comment_id = tables.comment_kind_id.0;
    loop {
        let node = cursor.node();
        let kind_id = node.kind_id();
        if kind_id == comment_id {
            mask.extend([syntax_types::kind_bits(Kind::Token(Token::Comment))]);
        } else if !node.is_named() {
            if let Some(&MappedToken::Known(tok)) = tables.token_by_id.get(usize::from(kind_id)) {
                mask.extend([syntax_types::kind_bits(Kind::Token(tok))]);
            }
        } else if cursor.goto_first_child() {
            continue;
        } else {
            // Leaf named production.
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return mask;
            }
        }
    }
}

/// Assert byte-scanner comments and token-kind bitsets match `tree-sitter-go` identically.
fn assert_matches_tree_sitter(full_source: &str) {
    let body = full_source.strip_prefix(BOM).unwrap_or(full_source);
    let bom_len = u32::try_from(full_source.len().saturating_sub(body.len())).unwrap_or(0_u32);
    let bom = Offset::from(bom_len);

    let mut parser = Parser::new();
    let lang = schemas::go_language();
    assert!(
        parser.set_language(&lang).is_ok(),
        "set tree-sitter-go language"
    );
    let Some(tree) = parser.parse(body, None) else {
        panic!("tree-sitter-go failed to parse fixture");
    };
    let root = tree.root_node();
    assert!(
        !root.has_error(),
        "fixture must be valid Go syntax: {full_source}"
    );

    let tables = schemas::build_tables();
    let source = SourceText(body);

    let mut got_comments = Vec::new();
    collect_comments_into(source, bom, &mut got_comments);
    let expected_comments = ts_collect_comments(root, source, bom, &tables);
    assert_eq!(
        got_comments.as_slice(),
        expected_comments.as_slice(),
        "comments mismatch for fixture:\n{full_source}"
    );

    let got_mask = collect_token_kinds(source);
    let expected_mask = ts_collect_token_kinds(root, source, &tables);
    for tok in Token::iter() {
        let bits = syntax_types::kind_bits(Kind::Token(tok));
        assert_eq!(
            got_mask[bits], expected_mask[bits],
            "token mask mismatch for {tok:?} in fixture:\n{full_source}"
        );
    }
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    assert_eq!(
        got_mask[ws_bits], expected_mask[ws_bits],
        "whitespace mask mismatch in fixture:\n{full_source}"
    );
}

#[test]
fn scanner_matches_tree_sitter_on_strings_runes_comments_and_bom() {
    let samples = [
        // Raw strings containing comment-like sequences, escaped quotes, and rune slashes.
        r#"package p

// leading line comment
/* block /* still same block */
const (
    raw = `// not a comment
/* also not a comment */
"quotes"`
    escaped = "hello \"// not a comment\" \\"
    runeSlash = '/'
    runeQuote = '\''
    runeDQuote = '"'
    runeBacktick = '`'
)
"#,
        // CRLF line endings with leading BOM and comments.
        "\u{feff}package crlf\r\n// line with crlf\r\n/* multi\r\nline */\r\nvar x = 1\r\n",
        // Numeric literals with dots, exponents, signs, and imaginary suffix (no Add/Sub/Period tokens).
        "package nums\nconst a = 3.14\nconst b = .5\nconst c = 1e+5\nconst d = 1e-5\nconst e = 0x1p-2\nconst f = 0x.8p+1i\nconst g = 0b10_10\nconst h = 0o7_7\nconst k = 0.\n",
        // Unicode identifiers containing keyword substrings (must not trigger keyword tokens).
        "package uni\nvar αif = 1\nvar ifα = 2\nvar _for = 3\n",
        // Trailing line comment with no trailing newline.
        "package eof\nvar a = 1 // trailing eof comment",
        // Minimal file without comments or operators.
        "package minimal\n",
    ];
    for sample in samples {
        assert_matches_tree_sitter(sample);
    }
}

#[test]
fn scanner_matches_tree_sitter_on_all_operators_delimiters_and_keywords() {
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
    var total int = 0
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
    assert_matches_tree_sitter(all_tokens_go);
}
