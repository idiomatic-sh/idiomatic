//! Typed scalar indices, bitmasks, and lowering work state for single-IR `DecisionDag` compilation.

/// Index into a clause's flat `ShapeIr` node arena (`0` = root, `1..64` = field targets).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct IrNodeIdx(
    /// Raw 16-bit node index.
    pub(crate) u16,
);

/// Original `edge_order`-sorted edge ordinal within a parent `CompiledShape`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct EdgeOrderIdx(
    /// Raw 16-bit edge ordinal.
    pub(crate) u16,
);

/// 64-bit bitmask over a node's `DagAtom` slice (`0..64`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct AtomBitMask(
    /// Raw 64-bit atom mask.
    pub(crate) u64,
);

/// 64-bit bitmask over a clause's lowered field node indices (`1..64`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FieldNodeMask(
    /// Raw 64-bit consumed-field mask.
    pub(crate) u64,
);

/// Index of one `DagAtom` inside a node's atom slice (`u8::MAX` when absent).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AtomSlotIdx(
    /// Raw 8-bit atom slot index.
    pub(crate) u8,
);

/// 64-bit bitmask over capture slots whose owner node is depended on by conditions.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct OwnerSlotMask(
    /// Raw 64-bit owner-dependency slot mask.
    pub(crate) u64,
);

/// 256-bit presence mask of bytes required by a shape's required needles.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RequiredByteMask(
    /// Four 64-bit bitmask words covering byte values `0..=255`.
    pub(crate) [u64; 4],
);
