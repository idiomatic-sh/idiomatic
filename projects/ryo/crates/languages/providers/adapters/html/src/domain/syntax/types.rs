//! HTML5 `Kind` vocabulary and file dialect recognition.

use super::constants::HTML_EXTENSIONS;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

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
        let Some((stem, ext)) = base.rsplit_once('.') else {
            return Self::Unsupported;
        };
        if stem.is_empty() {
            return Self::Unsupported;
        }
        if HTML_EXTENSIONS
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        {
            Self::Html
        } else {
            Self::Unsupported
        }
    }
}
