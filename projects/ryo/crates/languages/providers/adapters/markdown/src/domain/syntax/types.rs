//! Markdown `Kind` vocabulary and file extension recognition.

use super::constants::MARKDOWN_EXTENSIONS;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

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
        let Some((stem, ext)) = base.rsplit_once('.') else {
            return Self::Unsupported;
        };
        if stem.is_empty() {
            return Self::Unsupported;
        }
        if MARKDOWN_EXTENSIONS
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        {
            Self::Supported
        } else {
            Self::Unsupported
        }
    }
}
