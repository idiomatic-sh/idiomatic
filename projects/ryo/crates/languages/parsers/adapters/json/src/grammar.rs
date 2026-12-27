//! Zero-cost static grammar specialization separating strict RFC 8259 JSON from JSONC.

use crate::scan::JsonCursor;
use ryo_parser::ParseError;

/// Static empty-document policy specialized at compile time per grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JsonEmptyRoot {
    /// Reject empty or trivia-only documents (strict RFC 8259).
    Reject(&'static str),
    /// Accept empty or trivia-only documents as a bare `JsonText` root (JSONC).
    Accept,
}

/// Static trailing-comma acceptance rule specialized at compile time per grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JsonTrailingComma {
    /// Reject trailing commas before `}` or `]` (strict RFC 8259).
    Forbid,
    /// Accept trailing commas before `}` or `]` (JSONC).
    Allow,
}

/// Static compile-time grammar specialization eliminating runtime dialect branching.
pub(crate) trait JsonGrammar {
    /// Advance `cursor` past grammar-permitted trivia, failing on invalid comments.
    fn skip_trivia(cursor: &mut JsonCursor<'_>) -> Result<(), ParseError>;

    /// Static policy deciding whether an empty or trivia-only document is accepted.
    fn empty_root() -> JsonEmptyRoot;

    /// Static trailing-comma policy for object members and array elements.
    fn trailing_comma() -> JsonTrailingComma;
}

/// Strict RFC 8259 JSON grammar (no comments, no trailing commas, non-empty document, ASCII WS only).
pub(crate) struct StrictJsonGrammar;

impl JsonGrammar for StrictJsonGrammar {
    #[inline]
    fn skip_trivia(cursor: &mut JsonCursor<'_>) -> Result<(), ParseError> {
        cursor.skip_strict_whitespace();
        Ok(())
    }

    #[inline]
    fn empty_root() -> JsonEmptyRoot {
        JsonEmptyRoot::Reject("expected JSON value")
    }

    #[inline]
    fn trailing_comma() -> JsonTrailingComma {
        JsonTrailingComma::Forbid
    }
}

/// JSONC grammar allowing `//` and `/* ... */` comments, trailing commas, extra whitespace, and empty documents.
pub(crate) struct JsoncGrammar;

impl JsonGrammar for JsoncGrammar {
    #[inline]
    fn skip_trivia(cursor: &mut JsonCursor<'_>) -> Result<(), ParseError> {
        cursor.skip_jsonc_trivia()
    }

    #[inline]
    fn empty_root() -> JsonEmptyRoot {
        JsonEmptyRoot::Accept
    }

    #[inline]
    fn trailing_comma() -> JsonTrailingComma {
        JsonTrailingComma::Allow
    }
}
