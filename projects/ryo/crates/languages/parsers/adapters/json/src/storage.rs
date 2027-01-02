//! Passive reusable worker-local JSON/JSONC parser storage and `NodeKind` classification.

use crate::types::{EscapeState, Field, JsonArena, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::types::{BufferCapacity, LeafClass, ParsedTree, ParserSource};

impl NodeKind {
    /// Classify whether this node kind is an unescaped or backslash-escaped string literal.
    #[must_use = "returns the string escape classification for this node kind"]
    #[inline]
    pub const fn escape_state(self) -> EscapeState {
        match self {
            Self::EscapedString => EscapeState::Escaped,
            Self::JsonText
            | Self::Object
            | Self::Member
            | Self::Array
            | Self::String
            | Self::Number
            | Self::Boolean
            | Self::Null => EscapeState::Plain,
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
pub struct Storage {
    /// Passive reusable flat-node builder and explicit container stack.
    pub(crate) arena: JsonArena,
}

impl Storage {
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
        self.arena.reset_storage();
    }

    /// Parse strict RFC 8259 JSON into this reusable storage and return the flat preorder tree.
    ///
    /// # Errors
    /// Returns [`ParseError`] if strict RFC 8259 parsing or structural validation fails.
    pub fn parse_strict<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
        self.arena.parse_strict_into(source)?;
        if let Err(err) = self.arena.builder.validate_finished() {
            self.reset_storage();
            return Err(err);
        }
        let tree = self.arena.builder.finish()?;
        Ok(ParsedTree { tree, extra: () })
    }

    /// Parse JSONC into this reusable storage and return the flat preorder tree.
    ///
    /// # Errors
    /// Returns [`ParseError`] if JSONC parsing or structural validation fails.
    pub fn parse_jsonc<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
        self.arena.parse_jsonc_into(source)?;
        if let Err(err) = self.arena.builder.validate_finished() {
            self.reset_storage();
            return Err(err);
        }
        let tree = self.arena.builder.finish()?;
        Ok(ParsedTree { tree, extra: () })
    }
}
