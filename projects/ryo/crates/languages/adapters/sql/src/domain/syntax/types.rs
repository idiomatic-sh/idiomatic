//! SQL syntax kind union (`Node`, `Token`, `Extra`) and path recognition.

use super::constants::SQL_EXTENSION;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

/// Closed syntax-element kind enum combining SQL productions, lexical tokens, and extras.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete SQL AST production.
    Node(Node),
    /// Lexical SQL token.
    Token(Token),
    /// SQL whitespace, newline, comment, BOM, or error span.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// Recognition outcome for a candidate SQL source file path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SqlFileRecognition {
    /// Recognized `.sql` source file.
    SqlSource,
    /// Unrecognized file extension.
    Unsupported,
}

impl From<NameText<'_>> for SqlFileRecognition {
    fn from(path: NameText<'_>) -> Self {
        let raw = <&str>::from(path);
        if raw.as_bytes().contains(&0_u8) {
            return Self::Unsupported;
        }
        let tail = raw
            .len()
            .checked_sub(SQL_EXTENSION.len())
            .and_then(|start| raw.get(start..));
        if tail.is_some_and(|suffix| suffix.eq_ignore_ascii_case(SQL_EXTENSION)) {
            Self::SqlSource
        } else {
            Self::Unsupported
        }
    }
}
