//! JSON `Kind` vocabulary and file dialect recognition.

use super::constants::{
    EXT_CODE_WORKSPACE, EXT_GEOJSON, EXT_JSON, EXT_JSONC, EXT_TOPOJSON, EXT_WEBMANIFEST,
    PREFIX_JSCONFIG, PREFIX_TSCONFIG,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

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
        let ext = base
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map(|(_, extension)| extension);
        let has_json_ext = ext.is_some_and(|item| item.eq_ignore_ascii_case(EXT_JSON));
        let has_commented_ext = ext.is_some_and(|item| {
            item.eq_ignore_ascii_case(EXT_JSONC) || item.eq_ignore_ascii_case(EXT_CODE_WORKSPACE)
        });
        let has_strict_ext = ext.is_some_and(|item| {
            item.eq_ignore_ascii_case(EXT_WEBMANIFEST)
                || item.eq_ignore_ascii_case(EXT_GEOJSON)
                || item.eq_ignore_ascii_case(EXT_TOPOJSON)
        });
        let is_config_json = base.as_bytes().get(..8_usize).is_some_and(|prefix| {
            prefix.eq_ignore_ascii_case(PREFIX_TSCONFIG)
                || prefix.eq_ignore_ascii_case(PREFIX_JSCONFIG)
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
