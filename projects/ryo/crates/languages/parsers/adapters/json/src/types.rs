//! Compact 16-byte flat JSON/JSONC node kinds, structural fields, internal domain newtypes, and reusable arena state.

use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::{FlatNode, SiblingLink};

/// Compact 1-byte JSON/JSONC AST production kind stored inside `FlatNode<NodeKind, Field>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NodeKind {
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
pub enum EscapeState {
    /// Raw inner slice between quotes is already verbatim UTF-8 text.
    Plain,
    /// Raw inner slice contains at least one backslash escape sequence.
    Escaped,
}

/// Compact 1-byte structural field role stored inside `FlatNode<NodeKind, Field>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Field {
    /// Unnamed positional child (array element or object member).
    None,
    /// Member property key string (`member.name`).
    Name,
    /// Value child (`json-text.value` or `member.value`).
    Value,
}

/// Borrowed UTF-8 JSON/JSONC source text.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonSource<'a>(pub(crate) &'a str);

/// Borrowed raw UTF-8 JSON/JSONC byte slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonBytes<'a>(pub(crate) &'a [u8]);

/// Static byte slice of an exact JSON keyword token (`true`, `false`, `null`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonKeyword(pub(crate) &'static [u8]);

/// Static diagnostic message attached to a [`ryo_parser::tree::errors::ParseError::Syntax`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct ErrorMessage(pub(crate) &'static str);

/// Zero-based UTF-8 byte offset within the JSON/JSONC input buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct JsonBytePos(pub(crate) usize);

/// Single raw UTF-8 byte inspected by the lexical cursor.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JsonRawByte(pub(crate) u8);

/// 16-bit UTF-16 code unit decoded from four ASCII hex digits in `\uNNNN`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JsonHexCodeUnit(pub(crate) u32);

/// Static trailing-comma acceptance rule for object members and array elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JsonTrailingComma {
    /// Reject trailing commas before `}` or `]` (strict RFC 8259).
    Forbid,
    /// Accept trailing commas before `}` or `]` (JSONC).
    Allow,
}

/// Passive handle referencing an open branch node inside [`JsonFlatBuffer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JsonOpenHandle {
    /// Preorder index of the open branch node.
    pub(crate) index: NodeIndex,
}

/// Active open parent frame tracked inside [`JsonFlatBuffer`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonOpenFrame {
    /// Preorder index of the open branch node.
    pub(crate) index: NodeIndex,
    /// Most recently pushed direct child under this open branch.
    pub(crate) last_child: SiblingLink,
}

/// Passive reusable flat-preorder AST buffer owned by [`JsonArena`].
#[derive(Debug)]
pub(crate) struct JsonFlatBuffer {
    /// Contiguous 16-byte flat preorder JSON/JSONC AST nodes.
    pub(crate) nodes: Vec<FlatNode<NodeKind, Field>>,
    /// Explicit stack of open branch frames awaiting `close_node`.
    pub(crate) frames: Vec<JsonOpenFrame>,
    /// Most recent top-level node pushed outside any open frame.
    pub(crate) last_root: SiblingLink,
}

/// Open `Member` node handle tracked inside an active `{ ... }` object container.
#[derive(Clone, Copy, Debug)]
pub(crate) enum JsonOpenMember {
    /// No member currently awaiting its value.
    None,
    /// Active open `Member` branch handle awaiting closure after its value finishes.
    Open(JsonOpenHandle),
}

/// Explicit heap stack frame tracking one open `{ ... }` or `[ ... ]` container.
#[derive(Clone, Copy, Debug)]
pub(crate) enum JsonOpenContainer {
    /// Parsing members inside `{ ... }`.
    Object {
        /// Open `Object` branch handle inside [`JsonFlatBuffer`].
        handle: JsonOpenHandle,
        /// Active open `Member` branch handle when parsing its value.
        open_member: JsonOpenMember,
    },
    /// Parsing elements inside `[ ... ]`.
    Array {
        /// Open `Array` branch handle inside [`JsonFlatBuffer`].
        handle: JsonOpenHandle,
    },
}

/// Passive reusable flat-preorder builder and explicit container-stack arena.
#[derive(Debug)]
pub(crate) struct JsonArena {
    /// Reusable flat preorder AST buffer shrunk to [`RETAIN_NODE_CAP`] / [`RETAIN_STACK_CAP`] on reset.
    pub(crate) builder: JsonFlatBuffer,
    /// Reusable explicit container stack shrunk to [`RETAIN_STACK_CAP`] on reset.
    pub(crate) stack: Vec<JsonOpenContainer>,
}
