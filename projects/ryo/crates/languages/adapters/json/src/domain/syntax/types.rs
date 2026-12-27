//! JSON `Kind` vocabulary and file dialect recognition.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use std::ffi::OsStr;
use std::path::Path;

/// Every element kind in a JSON syntax tree: AST production, lexical token, or whitespace extra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete AST production.
    Node(Node),
    /// Lexical token or JSONC comment.
    Token(Token),
    /// Whitespace trivia.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::ErrorLex));

/// Recognized JSON file dialect derived from path or filename.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum JsonDialect {
    /// Standard RFC 8259 JSON (`.json`, `.webmanifest`, `.geojson`, `.topojson`).
    Strict,
    /// JSON with comments and trailing commas (`.jsonc`, `.code-workspace`, `tsconfig*.json`).
    Jsonc,
    /// Path is not recognized as JSON or JSONC.
    Unsupported,
}

impl From<NameText<'_>> for JsonDialect {
    fn from(file: NameText<'_>) -> Self {
        let raw = file.0;
        if raw.as_bytes().contains(&0_u8) {
            return Self::Unsupported;
        }
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
        let path = Path::new(base);
        let ext = path.extension().and_then(OsStr::to_str);
        let has_json_ext = ext.is_some_and(|item| item.eq_ignore_ascii_case("json"));
        let has_commented_ext = ext.is_some_and(|item| {
            item.eq_ignore_ascii_case("jsonc") || item.eq_ignore_ascii_case("code-workspace")
        });
        let has_strict_ext = ext.is_some_and(|item| {
            item.eq_ignore_ascii_case("webmanifest")
                || item.eq_ignore_ascii_case("geojson")
                || item.eq_ignore_ascii_case("topojson")
        });
        let is_config_json = base.as_bytes().get(..8_usize).is_some_and(|prefix| {
            prefix.eq_ignore_ascii_case(b"tsconfig") || prefix.eq_ignore_ascii_case(b"jsconfig")
        });
        if has_commented_ext || (has_json_ext && is_config_json) {
            Self::Jsonc
        } else if has_json_ext || has_strict_ext {
            Self::Strict
        } else {
            Self::Unsupported
        }
    }
}
