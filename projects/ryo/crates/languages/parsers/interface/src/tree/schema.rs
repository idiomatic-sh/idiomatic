//! Validated compact index and byte-offset edge schemas and `TryFrom` conversions.

use super::errors::ParseError;

/// Raw `u32` sentinel representing the absence of a node index in compact link fields.
pub const NO_NODE: u32 = u32::MAX;

/// Initial capacity reserved for iterative ancestor stacks during validation and traversal.
pub const DEFAULT_WALK_STACK_CAPACITY: usize = 64_usize;

/// Node-buffer capacity threshold above which flat-tree buffers grow gently (+25%).
pub const GENTLE_GROWTH_THRESHOLD: usize = 65_536_usize;

/// Fractional growth divisor (`cap / 4`, i.e., +25%) applied above [`GENTLE_GROWTH_THRESHOLD`].
pub const GENTLE_GROWTH_DIVISOR: usize = 4_usize;

/// Preorder index `0`, always occupied by the root node of a valid flat tree.
pub const NODE_INDEX_ROOT: NodeIndex = NodeIndex(0_u32);

/// Byte offset `0` at the beginning of a source buffer.
pub const SOURCE_OFFSET_ZERO: SourceOffset = SourceOffset(0_u32);

/// Checked compact 4-byte preorder index guaranteed strictly less than [`NO_NODE`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeIndex(pub(super) u32);

impl From<NodeIndex> for u32 {
    #[inline]
    fn from(index: NodeIndex) -> Self {
        index.0
    }
}

impl TryFrom<u32> for NodeIndex {
    type Error = ParseError;

    #[inline]
    fn try_from(raw: u32) -> Result<Self, Self::Error> {
        if raw == NO_NODE {
            let overflow: usize = match NO_NODE.try_into() {
                Ok(wide) => wide,
                Err(_) => usize::MAX,
            };
            return Err(ParseError::NodeIndexOverflow { index: overflow });
        }
        Ok(Self(raw))
    }
}

impl TryFrom<usize> for NodeIndex {
    type Error = ParseError;

    #[inline]
    fn try_from(raw: usize) -> Result<Self, Self::Error> {
        let Ok(narrow): Result<u32, _> = raw.try_into() else {
            return Err(ParseError::NodeIndexOverflow { index: raw });
        };
        if narrow == NO_NODE {
            return Err(ParseError::NodeIndexOverflow { index: raw });
        }
        Ok(Self(narrow))
    }
}

/// Checked compact 4-byte UTF-8 byte offset within a parsed source buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceOffset(pub(super) u32);

impl From<u32> for SourceOffset {
    #[inline]
    fn from(raw: u32) -> Self {
        Self(raw)
    }
}

impl From<SourceOffset> for u32 {
    #[inline]
    fn from(offset: SourceOffset) -> Self {
        offset.0
    }
}

impl TryFrom<usize> for SourceOffset {
    type Error = ParseError;

    #[inline]
    fn try_from(raw: usize) -> Result<Self, Self::Error> {
        match raw.try_into() {
            Ok(narrow) => Ok(Self(narrow)),
            Err(_) => Err(ParseError::SourceTooLarge { byte_len: raw }),
        }
    }
}
