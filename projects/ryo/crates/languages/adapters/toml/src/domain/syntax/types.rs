//! TOML `Kind` vocabulary and file recognition.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use std::ffi::OsStr;
use std::path::Path;

/// Every element kind in a TOML syntax tree: AST production, lexical token, or whitespace extra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete AST production.
    Node(Node),
    /// Lexical token or comment.
    Token(Token),
    /// Whitespace trivia.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::ErrorLex));

/// Whether a file path is recognized as TOML.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TomlFileRecognition {
    /// Recognized TOML file (`.toml` or standard TOML lock/manifest filename).
    Supported,
    /// Path is not recognized as TOML.
    Unsupported,
}

impl From<NameText<'_>> for TomlFileRecognition {
    fn from(file: NameText<'_>) -> Self {
        let raw = file.0;
        if raw.as_bytes().contains(&0_u8) {
            return Self::Unsupported;
        }
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
        let path = Path::new(base);
        let ext = path.extension().and_then(OsStr::to_str);
        let is_toml_ext = ext.is_some_and(|item| item.eq_ignore_ascii_case("toml"));
        let is_known_file = matches!(base, "Cargo.lock" | "uv.lock" | "poetry.lock" | "Pipfile");
        if is_toml_ext || is_known_file {
            Self::Supported
        } else {
            Self::Unsupported
        }
    }
}
