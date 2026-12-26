//! Markdown `Kind` vocabulary and file extension recognition.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use std::ffi::OsStr;
use std::path::Path;

/// Every element kind in a Markdown syntax tree: AST production, lexical token, or trivia extra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete `CommonMark` / GFM AST production.
    Node(Node),
    /// Lexical token.
    Token(Token),
    /// Whitespace or BOM trivia.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::ErrorLex));

/// Whether a path is recognized as a Markdown document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MarkdownFileRecognition {
    /// Recognized Markdown extension (`.md`, `.markdown`, `.mkd`, `.mkdn`, `.mdown`, `.mdx`).
    Supported,
    /// Path is not recognized as Markdown.
    Unsupported,
}

impl From<NameText<'_>> for MarkdownFileRecognition {
    fn from(file: NameText<'_>) -> Self {
        let raw = file.0;
        if raw.as_bytes().contains(&0_u8) {
            return Self::Unsupported;
        }
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
        let ext = Path::new(base)
            .extension()
            .and_then(OsStr::to_str);
        if ext.is_some_and(|item| {
            item.eq_ignore_ascii_case("md")
                || item.eq_ignore_ascii_case("markdown")
                || item.eq_ignore_ascii_case("mkd")
                || item.eq_ignore_ascii_case("mkdn")
                || item.eq_ignore_ascii_case("mdown")
                || item.eq_ignore_ascii_case("mdx")
        }) {
            Self::Supported
        } else {
            Self::Unsupported
        }
    }
}
