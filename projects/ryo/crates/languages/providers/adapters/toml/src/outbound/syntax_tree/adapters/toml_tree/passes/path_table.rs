//! Immutable O(N + L) parent-linked canonical TOML path trie and reusable materialization scratch.

use super::super::constants::{SCRATCH_RETAIN_BYTES, SCRATCH_RETAIN_SEGMENTS};
use super::super::schemas;
use super::super::types::{TomlKeyPos, TomlNodeId, TomlText, TomlTextBuf};
use core::fmt::Write as _;

/// Closed outcome of materializing one TOML node's canonical dotted path into `PathScratch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum PathLookup {
    /// Node id is out of bounds for this arena.
    Absent,
    /// Exact canonical dotted path materialized into `PathScratch::output`.
    Found,
    /// Internal trie invariant failed during traversal.
    Invariant,
}

/// Dense index into [`PathTable::segments`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct SegmentId(pub(super) u32);

/// Dense index into [`PathTable::nodes`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct PathNodeIdx(pub(super) u32);

/// Zero-based array element or `[[array-table]]` occurrence index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ArrayElemIdx(pub(super) usize);

/// Segment depth from document root in the canonical path trie.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PathDepth(pub(super) usize);

/// Count of allocated trie path nodes in asymptotic memory tests.
#[cfg(test)]
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct TomlPathNodeCount(pub(in super::super) usize);

/// Total interned UTF-8 segment bytes in asymptotic memory tests.
#[cfg(test)]
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct TomlSegmentBytes(pub(in super::super) usize);

/// Asymptotic path-table size statistics used by unit tests.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct PathTableStats {
    /// Number of trie path nodes allocated.
    pub(in super::super) node_count: TomlPathNodeCount,
    /// Total interned UTF-8 segment bytes.
    pub(in super::super) segment_bytes: TomlSegmentBytes,
}

/// Parent link in the O(N) parent-linked canonical TOML path trie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ParentPath {
    /// Document root / empty canonical path (`""`).
    Root,
    /// Child of an existing [`PathNode`].
    Node(PathNodeIdx),
}

/// Single canonical path step (either an interned key segment or an array/array-table index).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum PathSegment {
    /// Interned canonical key segment stored once in [`PathTable::segment_buf`].
    Text(SegmentId),
    /// Zero-based array element or `[[array-table]]` occurrence index.
    Index(ArrayElemIdx),
}

/// Half-open UTF-8 byte range inside [`PathTable::segment_buf`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SegmentRange {
    /// Inclusive start byte offset in `segment_buf`.
    pub(super) start: TomlKeyPos,
    /// Exclusive end byte offset in `segment_buf`.
    pub(super) end: TomlKeyPos,
}

/// One segment node in the parent-linked canonical TOML path trie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PathNode {
    /// Parent path node (or root).
    pub(super) parent: ParentPath,
    /// Canonical segment added at this edge.
    pub(super) segment: PathSegment,
    /// Segment depth from root (`1` for top-level keys).
    pub(super) depth: PathDepth,
}

/// Reusable scratch buffers for on-demand canonical path materialization without per-call allocation.
pub(in super::super) struct PathScratch {
    /// Bottom-up segments collected from leaf to root, formatted in reverse.
    segments: Vec<PathSegment>,
    /// Reused UTF-8 materialization buffer.
    output: TomlTextBuf,
}

impl PathScratch {
    /// Construct an empty scratch buffer pair.
    pub(in super::super) const fn empty() -> Self {
        Self {
            segments: Vec::new(),
            output: TomlTextBuf(String::new()),
        }
    }

    /// Borrow the formatted canonical dotted path produced by [`PathTable::fill_path`].
    #[inline]
    pub(in super::super) fn as_text(&self) -> TomlText<'_> {
        TomlText(self.output.0.as_str())
    }

    /// Cap reusable scratch allocations and restore into `slot` when larger.
    pub(in super::super) fn restore_into(mut self, slot: &mut Self) {
        if self.output.0.capacity() > SCRATCH_RETAIN_BYTES {
            self.output.0.clear();
            self.output.0.shrink_to(SCRATCH_RETAIN_BYTES);
        }
        if self.segments.capacity() > SCRATCH_RETAIN_SEGMENTS {
            self.segments.clear();
            self.segments.shrink_to(SCRATCH_RETAIN_SEGMENTS);
        }
        if self.output.0.capacity() >= slot.output.0.capacity() {
            *slot = self;
        }
    }
}

/// Lazily constructed immutable O(N + L) parent-linked canonical dotted path table indexed by `TomlNodeId`.
pub(in super::super) struct PathTable {
    /// Contiguous UTF-8 storage for all distinct canonical key segments.
    pub(super) segment_buf: TomlTextBuf,
    /// Byte ranges inside `segment_buf` indexed by `SegmentId`.
    pub(super) segments: Box<[SegmentRange]>,
    /// Parent-linked canonical path trie nodes (`O(N)` nodes even for wide arrays or deep keys).
    pub(super) nodes: Box<[PathNode]>,
    /// Canonical path slot per `TomlNodeId`.
    pub(super) slot_by_id: Box<[ParentPath]>,
}

impl PathTable {
    /// Materialize the canonical dotted path for `node` into reusable `scratch`.
    #[inline]
    pub(in super::super) fn fill_path(
        &self,
        node: TomlNodeId,
        scratch: &mut PathScratch,
    ) -> PathLookup {
        let idx = schemas::u32_to_usize(node.0);
        let Some(&slot) = self.slot_by_id.get(idx) else {
            return PathLookup::Absent;
        };
        scratch.segments.clear();
        scratch.output.0.clear();
        let leaf_idx = match slot {
            ParentPath::Root => return PathLookup::Found,
            ParentPath::Node(node_idx) => node_idx,
        };
        let Some(leaf) = self.nodes.get(schemas::u32_to_usize(leaf_idx.0)) else {
            return PathLookup::Invariant;
        };

        let mut remaining = leaf.depth.0;
        let mut cursor = ParentPath::Node(leaf_idx);
        while let ParentPath::Node(node_idx) = cursor {
            let Some(next_remaining) = remaining.checked_sub(1_usize) else {
                return PathLookup::Invariant;
            };
            remaining = next_remaining;
            let Some(path_node) = self.nodes.get(schemas::u32_to_usize(node_idx.0)) else {
                return PathLookup::Invariant;
            };
            scratch.segments.push(path_node.segment);
            cursor = path_node.parent;
        }
        if remaining != 0_usize {
            return PathLookup::Invariant;
        }

        for (step, &seg) in scratch.segments.iter().rev().enumerate() {
            if step > 0_usize {
                scratch.output.0.push('.');
            }
            match seg {
                PathSegment::Text(seg_id) => {
                    let seg_pos = schemas::u32_to_usize(seg_id.0);
                    let Some(range) = self.segments.get(seg_pos) else {
                        return PathLookup::Invariant;
                    };
                    let Some(text) = self.segment_buf.0.get(range.start.0..range.end.0) else {
                        return PathLookup::Invariant;
                    };
                    scratch.output.0.push_str(text);
                }
                PathSegment::Index(index) => {
                    if write!(scratch.output.0, "{}", index.0).is_err() {
                        return PathLookup::Invariant;
                    }
                }
            }
        }
        PathLookup::Found
    }

    /// Return trie node count and interned segment bytes for asymptotic memory tests.
    #[cfg(test)]
    pub(in super::super) const fn stats(&self) -> PathTableStats {
        PathTableStats {
            node_count: TomlPathNodeCount(self.nodes.len()),
            segment_bytes: TomlSegmentBytes(self.segment_buf.0.len()),
        }
    }
}
