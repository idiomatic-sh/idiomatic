//! YAML `Kind` vocabulary and file recognition.

use super::constants::{YAML_EXTENSION, YML_EXTENSION};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

/// Every element kind in a YAML syntax tree: AST production, lexical token, or extra trivia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete AST production.
    Node(Node),
    /// Lexical token or `#` comment.
    Token(Token),
    /// Whitespace or recovery error extra.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::ErrorLex));

/// Recognition outcome for a candidate YAML file path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum YamlFileRecognition {
    /// Path is a recognized YAML file (`.yaml`, `.yml`).
    Recognized,
    /// Path is not recognized as YAML.
    Unsupported,
}

impl From<NameText<'_>> for YamlFileRecognition {
    fn from(file: NameText<'_>) -> Self {
        let raw = file.0;
        if raw.as_bytes().contains(&0_u8) {
            return Self::Unsupported;
        }
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
        let ext = base
            .rsplit_once('.')
            .and_then(|(stem, suffix)| if stem.is_empty() { None } else { Some(suffix) });
        if ext.is_some_and(|item| {
            item.eq_ignore_ascii_case(YAML_EXTENSION) || item.eq_ignore_ascii_case(YML_EXTENSION)
        }) {
            Self::Recognized
        } else {
            Self::Unsupported
        }
    }
}
