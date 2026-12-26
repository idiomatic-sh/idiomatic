//! CSS syntax kind union (`Node`, `Token`, `Extra`) and path recognition.

use super::constants::CSS_EXTENSION;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

/// Closed syntax-element kind enum combining CSS productions, lexical tokens, and extras.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete CSS Syntax Level 3 production.
    Node(Node),
    /// Lexical CSS Syntax Level 3 token.
    Token(Token),
    /// Non-standard comment, BOM, or error span.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// Recognition outcome for a candidate CSS source file path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CssFileRecognition {
    /// Recognized `.css` stylesheet file.
    CssSource,
    /// Unrecognized file extension.
    Unsupported,
}

impl From<NameText<'_>> for CssFileRecognition {
    fn from(path: NameText<'_>) -> Self {
        let raw = <&str>::from(path);
        let tail = raw
            .len()
            .checked_sub(CSS_EXTENSION.len())
            .and_then(|start| raw.get(start..));
        if tail.is_some_and(|suffix| suffix.eq_ignore_ascii_case(CSS_EXTENSION)) {
            Self::CssSource
        } else {
            Self::Unsupported
        }
    }
}
