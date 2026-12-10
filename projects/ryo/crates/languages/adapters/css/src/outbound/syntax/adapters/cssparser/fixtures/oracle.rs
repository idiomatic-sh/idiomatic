//! The library's own reading of a file, compared with the rows: what the oracle rail of the conformance holds the relations to.

use crate::fixtures::contract::OracleRows;
use cssparser::{Parser, Token};
use ryo_language::Relation;

/// Collects every top-level comment text `cssparser` tokenizes in `text`.
fn collect_comments(parser: &mut Parser<'_>, out: &mut Vec<String>) {
    while let Ok(token) = parser.next_including_whitespace_and_comments().cloned() {
        match token {
            Token::Comment(body) => out.push(body.to_owned()),
            Token::Function(_)
            | Token::ParenthesisBlock
            | Token::SquareBracketBlock
            | Token::CurlyBracketBlock => {
                if parser
                    .parse_nested_block(|inner| -> Result<(), cssparser::ParseError<()>> {
                        collect_comments(inner, out);
                        Ok(())
                    })
                    .is_err()
                {}
            }
            Token::Ident(_)
            | Token::AtKeyword(_)
            | Token::Hash(_)
            | Token::IDHash(_)
            | Token::QuotedString(_)
            | Token::UnquotedUrl(_)
            | Token::Delim(_)
            | Token::Number { .. }
            | Token::Percentage { .. }
            | Token::Dimension { .. }
            | Token::WhiteSpace(_)
            | Token::Colon
            | Token::Semicolon
            | Token::Comma
            | Token::IncludeMatch
            | Token::DashMatch
            | Token::PrefixMatch
            | Token::SuffixMatch
            | Token::SubstringMatch
            | Token::CDO
            | Token::CDC
            | Token::BadUrl(_)
            | Token::BadString(_)
            | Token::CloseParenthesis
            | Token::CloseSquareBracket
            | Token::CloseCurlyBracket => {}
        }
    }
}

/// What the library reads in `text` that `rows` do not say: the differences, none when the rows agree.
pub(crate) fn oracle(text: &str, rows: &OracleRows) -> Vec<String> {
    let mut parser = Parser::new(text);
    let mut comments = Vec::new();
    collect_comments(&mut parser, &mut comments);
    let mut diffs = Vec::new();
    let seen = rows.of(Relation::Comment).len();
    if comments.len() != seen {
        diffs.push(format!(
            "comment count mismatch: cssparser found {}, rows had {seen}",
            comments.len()
        ));
    }
    diffs
}
