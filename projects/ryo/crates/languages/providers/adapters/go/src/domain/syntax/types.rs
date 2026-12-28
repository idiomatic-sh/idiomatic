//! Go syntax kind union (`Node`, `Token`, `Extra`) and path recognition.

use super::constants::GO_EXTENSION;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

/// Closed syntax-element kind enum combining Go productions, lexical tokens, and extras.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Named Go AST production.
    Node(Node),
    /// Lexical Go token or comment.
    Token(Token),
    /// Non-standard whitespace or error span.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// Recognition outcome for a candidate Go source file path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoFileRecognition {
    /// Recognized `.go` source file.
    GoSource,
    /// Unrecognized file extension.
    Unsupported,
}

impl From<NameText<'_>> for GoFileRecognition {
    fn from(path: NameText<'_>) -> Self {
        let raw: &str = path.into();
        if raw.ends_with(GO_EXTENSION) {
            Self::GoSource
        } else {
            Self::Unsupported
        }
    }
}
