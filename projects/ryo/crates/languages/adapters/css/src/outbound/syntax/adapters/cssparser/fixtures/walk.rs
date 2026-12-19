//! The library's own tree of a file, in the language's kinds: what the shape rail of the conformance holds our tree to.
//! It parses the text with `cssparser` directly and gathers each token with its byte range, naming nothing of the adapter.
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{Leafness, Walked};
use cssparser::{Parser, Token as CssToken};
use ryo_language::Offset;

/// Maps one `cssparser::Token` directly to CSS `Kind` without naming adapter schemas.
const fn token_to_kind(token: &CssToken<'_>) -> Kind {
    match token {
        CssToken::Ident(_) => Kind::Token(Token::Ident),
        CssToken::AtKeyword(_) => Kind::Token(Token::AtKeyword),
        CssToken::Hash(_) | CssToken::IDHash(_) => Kind::Token(Token::Hash),
        CssToken::QuotedString(_) => Kind::Token(Token::String),
        CssToken::UnquotedUrl(_) => Kind::Token(Token::Url),
        CssToken::Delim(_)
        | CssToken::IncludeMatch
        | CssToken::DashMatch
        | CssToken::PrefixMatch
        | CssToken::SuffixMatch
        | CssToken::SubstringMatch => Kind::Token(Token::Delim),
        CssToken::Number { .. } => Kind::Token(Token::Number),
        CssToken::Percentage { .. } => Kind::Token(Token::Percentage),
        CssToken::Dimension { .. } => Kind::Token(Token::Dimension),
        CssToken::WhiteSpace(_) => Kind::Token(Token::Whitespace),
        CssToken::Comment(_) => Kind::Extra(Extra::Comment),
        CssToken::Colon => Kind::Token(Token::Colon),
        CssToken::Semicolon => Kind::Token(Token::Semicolon),
        CssToken::Comma => Kind::Token(Token::Comma),
        CssToken::CDO => Kind::Token(Token::Cdo),
        CssToken::CDC => Kind::Token(Token::Cdc),
        CssToken::Function(_) => Kind::Token(Token::Function),
        CssToken::ParenthesisBlock => Kind::Token(Token::LeftParenthesis),
        CssToken::SquareBracketBlock => Kind::Token(Token::LeftSquare),
        CssToken::CurlyBracketBlock => Kind::Token(Token::LeftCurly),
        CssToken::BadUrl(_) => Kind::Token(Token::BadUrl),
        CssToken::BadString(_) => Kind::Token(Token::BadString),
        CssToken::CloseParenthesis => Kind::Token(Token::RightParenthesis),
        CssToken::CloseSquareBracket => Kind::Token(Token::RightSquare),
        CssToken::CloseCurlyBracket => Kind::Token(Token::RightCurly),
    }
}

/// The library's tree of `text`: parsed by `cssparser`, each token gathered with its range.
pub(crate) fn walked(text: &str) -> Walked {
    let length = Offset::from(u32::try_from(text.len()).unwrap_or(u32::MAX));
    let mut parser = Parser::new(text);
    let mut children = Vec::new();
    loop {
        let start = Offset::from(u32::try_from(parser.position().byte_index()).unwrap_or(u32::MAX));
        let Ok(token) = parser.next_including_whitespace_and_comments() else {
            break;
        };
        let kind = syntax_types::kind_bits(token_to_kind(token));
        let end = Offset::from(u32::try_from(parser.position().byte_index()).unwrap_or(u32::MAX));
        children.push(Walked {
            kind,
            leaf: Leafness::Token,
            start,
            end,
            children: Vec::new(),
        });
    }
    Walked {
        kind: syntax_types::kind_bits(Kind::Node(Node::Stylesheet)),
        leaf: Leafness::Node,
        start: Offset::from(0_u32),
        end: length,
        children,
    }
}
