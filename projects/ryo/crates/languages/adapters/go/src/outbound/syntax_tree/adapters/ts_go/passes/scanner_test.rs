//! Pure-Rust Go lexer and SWAR comment-scanner tests (strings, runes, comments, BOM, operators, keywords).

use super::super::super::constants::BOM;
use super::super::super::types::SourceText;
use super::super::lexer;
use super::collect_comments_into;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{Flag, Offset};
use strum::IntoEnumIterator as _;

#[test]
fn scanner_handles_strings_runes_comments_and_bom() {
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
    let body = sample.strip_prefix(BOM).expect("leading BOM");
    let bom = Offset::from(u32::try_from(sample.len() - body.len()).expect("bom len"));
    let mut comments = Vec::new();
    collect_comments_into(SourceText(body), bom, &mut comments);
    assert_eq!(comments.len(), 3_usize);
    assert_eq!(
        sample.get(
            usize::try_from(u32::from(comments[0].body.start)).expect("start")
                ..usize::try_from(u32::from(comments[0].body.end)).expect("end")
        ),
        Some(" leading line comment")
    );
    assert_eq!(
        sample.get(
            usize::try_from(u32::from(comments[1].body.start)).expect("start")
                ..usize::try_from(u32::from(comments[1].body.end)).expect("end")
        ),
        Some(" block /* still same block ")
    );
    assert_eq!(
        sample.get(
            usize::try_from(u32::from(comments[2].body.start)).expect("start")
                ..usize::try_from(u32::from(comments[2].body.end)).expect("end")
        ),
        Some(" trailing eof comment")
    );

    let mut toks = Vec::new();
    let mask = lexer::lex_go(SourceText(body), bom, &mut toks).expect("lex valid Go");
    assert_eq!(
        mask[syntax_types::kind_bits(Kind::Token(Token::Comment))],
        Flag::Raised
    );
    assert_eq!(
        mask[syntax_types::kind_bits(Kind::Token(Token::Backtick))],
        Flag::Raised
    );
    assert_eq!(
        mask[syntax_types::kind_bits(Kind::Token(Token::DoubleQuote))],
        Flag::Raised
    );
    assert_eq!(
        mask[syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))],
        Flag::Raised
    );
}

#[test]
fn lexer_mask_covers_all_go_operators_delimiters_and_keywords() {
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
    let mut toks = Vec::new();
    let mask = lexer::lex_go(SourceText(all_tokens_go), Offset::from(0_u32), &mut toks)
        .expect("lex all Go tokens");
    for tok in Token::iter() {
        let bits = syntax_types::kind_bits(Kind::Token(tok));
        assert_eq!(mask[bits], Flag::Raised, "missing token bit for {tok:?}");
    }
}
