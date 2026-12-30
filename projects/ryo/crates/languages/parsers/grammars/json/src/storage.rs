//! Passive reusable worker-local JSON/JSONC parser storage and `JsonNodeKind` classification.

use crate::types::{JsonArena, JsonEscapeState, JsonField, JsonNodeKind};
use ryo_parser::{BufferCapacity, LeafClass, ParseError, ParsedTree, ParserSource};

impl JsonNodeKind {
    /// Classify whether this node kind is an unescaped or backslash-escaped string literal.
    #[must_use = "returns the string escape classification for this node kind"]
    #[inline]
    pub const fn escape_state(self) -> JsonEscapeState {
        match self {
            Self::EscapedString => JsonEscapeState::Escaped,
            Self::JsonText
            | Self::Object
            | Self::Member
            | Self::Array
            | Self::String
            | Self::Number
            | Self::Boolean
            | Self::Null => JsonEscapeState::Plain,
        }
    }

    /// Classify whether this production kind is structurally a scalar leaf or a container branch.
    #[must_use = "returns whether this node kind is a leaf or branch production"]
    #[inline]
    pub const fn leaf_class(self) -> LeafClass {
        match self {
            Self::String | Self::EscapedString | Self::Number | Self::Boolean | Self::Null => {
                LeafClass::Leaf
            }
            Self::JsonText | Self::Object | Self::Member | Self::Array => LeafClass::Branch,
        }
    }
}

/// Passive reusable worker-local scratch storage for iterative flat preorder JSON/JSONC parsing.
#[derive(Debug)]
pub struct JsonParserStorage {
    /// Passive reusable flat-node builder and explicit container stack.
    pub(crate) arena: JsonArena,
}

impl JsonParserStorage {
    /// Allocate fresh empty worker-local scratch storage with default initial stack capacity.
    #[must_use = "returns reusable worker-local JSON parser storage"]
    #[inline]
    pub fn empty() -> Self {
        Self {
            arena: JsonArena::empty(),
        }
    }

    /// Total retained element capacity across primary reusable AST/parser buffers.
    #[must_use = "returns total retained JSON parser buffer capacity"]
    #[inline]
    pub fn retained_capacity(&self) -> BufferCapacity {
        self.arena.retained_capacity()
    }

    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    #[inline]
    pub fn reset_storage(&mut self) {
        self.arena.reset();
    }

    /// Parse strict RFC 8259 JSON into this storage and lend a validated flat preorder tree.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates RFC 8259 JSON syntax or 32-bit bounds.
    #[inline]
    pub fn parse_strict<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        self.arena.parse_strict(source)
    }

    /// Parse JSON with comments and trailing commas (JSONC) into this storage and lend a validated flat preorder tree.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates JSONC syntax or 32-bit bounds.
    #[inline]
    pub fn parse_jsonc<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        self.arena.parse_jsonc(source)
    }
}
