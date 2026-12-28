//! HTML5 `Kind` vocabulary and file dialect recognition.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use std::ffi::OsStr;
use std::path::Path;

/// Every element kind in an HTML5 syntax tree: AST production, lexical token, or whitespace extra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete HTML5 AST production.
    Node(Node),
    /// HTML5 lexical token.
    Token(Token),
    /// Whitespace trivia.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::ErrorLex));

/// Recognized HTML file dialect derived from path or filename.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HtmlDialect {
    /// Standard WHATWG HTML5 document (`.html`, `.htm`, `.xhtml`, `.shtml`).
    Html,
    /// Path is not recognized as HTML.
    Unsupported,
}

impl From<NameText<'_>> for HtmlDialect {
    fn from(file: NameText<'_>) -> Self {
        let raw = file.0;
        if raw.as_bytes().contains(&0_u8) {
            return Self::Unsupported;
        }
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
        let path = Path::new(base);
        let ext = path.extension().and_then(OsStr::to_str);
        if ext.is_some_and(|item| {
            item.eq_ignore_ascii_case("html")
                || item.eq_ignore_ascii_case("htm")
                || item.eq_ignore_ascii_case("xhtml")
                || item.eq_ignore_ascii_case("shtml")
        }) {
            Self::Html
        } else {
            Self::Unsupported
        }
    }
}
