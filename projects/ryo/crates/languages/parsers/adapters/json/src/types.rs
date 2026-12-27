//! Compact 16-byte flat JSON/JSONC node kinds, structural fields, stateless parsers, and reusable storage.

use crate::constants::{PARSE_STACK_INIT_CAP, RETAIN_NODE_CAP, RETAIN_STACK_CAP};
use ryo_parser::{
    BufferCapacity, FlatTreeBuilder, LeafClass, OpenNodeHandle, ParserStorageServicePort,
};

/// Compact 1-byte JSON/JSONC AST production kind stored inside [`FlatNode<JsonNodeKind, JsonField>`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum JsonNodeKind {
    /// Document root (`JSON-text` per RFC 8259 §2).
    JsonText,
    /// JSON object (`{ ... }`).
    Object,
    /// Object member (`"name": value`).
    Member,
    /// JSON array (`[ ... ]`).
    Array,
    /// Unescaped JSON string literal whose inner slice between quotes is verbatim UTF-8.
    String,
    /// JSON string literal containing at least one backslash escape sequence.
    EscapedString,
    /// JSON number literal.
    Number,
    /// JSON boolean literal (`true` or `false`).
    Boolean,
    /// JSON null literal (`null`).
    Null,
}

/// Whether a JSON string literal requires RFC 8259 backslash escape decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum JsonEscapeState {
    /// Raw inner slice between quotes is already verbatim UTF-8 text.
    Plain,
    /// Raw inner slice contains at least one backslash escape sequence.
    Escaped,
}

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

/// Compact 1-byte structural field role stored inside [`FlatNode<JsonNodeKind, JsonField>`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum JsonField {
    /// Unnamed positional child (array element or object member).
    None,
    /// Member property key string (`member.name`).
    Name,
    /// Value child (`json-text.value` or `member.value`).
    Value,
}

/// Open `Member` node handle tracked inside an active `{ ... }` object container.
#[derive(Clone, Copy, Debug)]
pub(crate) enum JsonOpenMember {
    /// No member currently awaiting its value.
    None,
    /// Active open `Member` branch handle awaiting closure after its value finishes.
    Open(OpenNodeHandle),
}

/// Explicit heap stack frame tracking one open `{ ... }` or `[ ... ]` container.
#[derive(Clone, Copy, Debug)]
pub(crate) enum JsonOpenContainer {
    /// Parsing members inside `{ ... }`.
    Object {
        /// Open `Object` branch handle inside [`FlatTreeBuilder`].
        handle: OpenNodeHandle,
        /// Active open `Member` branch handle when parsing its value.
        open_member: JsonOpenMember,
    },
    /// Parsing elements inside `[ ... ]`.
    Array {
        /// Open `Array` branch handle inside [`FlatTreeBuilder`].
        handle: OpenNodeHandle,
    },
}

/// Reusable worker-local scratch storage for iterative flat preorder JSON/JSONC parsing.
#[derive(Debug)]
pub struct JsonParserStorage {
    /// Reusable flat preorder AST builder shrunk to [`RETAIN_NODE_CAP`] / [`RETAIN_STACK_CAP`] on reset.
    pub(crate) builder: FlatTreeBuilder<JsonNodeKind, JsonField>,
    /// Reusable explicit container stack shrunk to [`RETAIN_STACK_CAP`] on reset.
    pub(crate) stack: Vec<JsonOpenContainer>,
}

impl JsonParserStorage {
    /// Allocate fresh empty worker-local scratch storage with default initial stack capacity.
    #[must_use = "returns reusable worker-local JSON parser storage"]
    #[inline]
    pub fn empty() -> Self {
        Self {
            builder: FlatTreeBuilder::with_capacity(
                BufferCapacity::from(0_usize),
                BufferCapacity::from(PARSE_STACK_INIT_CAP),
            ),
            stack: Vec::with_capacity(PARSE_STACK_INIT_CAP),
        }
    }
}

impl ParserStorageServicePort for JsonParserStorage {
    #[inline]
    fn retained_capacity(&self) -> BufferCapacity {
        let nodes_cap = usize::from(self.builder.retained_node_capacity());
        let frames_cap = usize::from(self.builder.retained_frame_capacity());
        let stack_cap = self.stack.capacity();
        BufferCapacity::from(nodes_cap.max(frames_cap).max(stack_cap))
    }

    #[inline]
    fn reset_storage(&mut self) {
        self.builder.reset(
            BufferCapacity::from(RETAIN_NODE_CAP),
            BufferCapacity::from(RETAIN_STACK_CAP),
        );
        self.stack.clear();
        if self.stack.capacity() > RETAIN_STACK_CAP {
            self.stack.shrink_to(RETAIN_STACK_CAP);
        }
    }
}

/// Stateless strict RFC 8259 JSON flat preorder parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonParser;

/// Stateless JSON with Comments and trailing commas (JSONC) flat preorder parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsoncParser;

/// Borrowed strict RFC 8259 parse session binding [`JsonParser`] with reusable [`JsonParserStorage`].
#[derive(Debug)]
pub struct JsonParserSession<'a> {
    /// Immutable strict JSON parser.
    pub(crate) parser: &'a JsonParser,
    /// Reusable worker-local scratch storage.
    pub(crate) storage: &'a mut JsonParserStorage,
}

impl<'a> From<(&'a JsonParser, &'a mut JsonParserStorage)> for JsonParserSession<'a> {
    #[inline]
    fn from((parser, storage): (&'a JsonParser, &'a mut JsonParserStorage)) -> Self {
        Self { parser, storage }
    }
}

/// Borrowed JSONC parse session binding [`JsoncParser`] with reusable [`JsonParserStorage`].
#[derive(Debug)]
pub struct JsoncParserSession<'a> {
    /// Immutable JSONC parser.
    pub(crate) parser: &'a JsoncParser,
    /// Reusable worker-local scratch storage.
    pub(crate) storage: &'a mut JsonParserStorage,
}

impl<'a> From<(&'a JsoncParser, &'a mut JsonParserStorage)> for JsoncParserSession<'a> {
    #[inline]
    fn from((parser, storage): (&'a JsoncParser, &'a mut JsonParserStorage)) -> Self {
        Self { parser, storage }
    }
}
