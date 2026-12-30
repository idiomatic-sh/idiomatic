//! O(log N) flat disjoint reachability index with Euler-tour LCA for zero-parent-walk lookups.

use super::super::types::OxcBytePos;
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::AstKind;
use oxc_span::{GetSpan as _, Span};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;

/// Dense 32-bit index into `ReachabilityMap::regions`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct RegionRawIdx(u32);

/// Euler-tour position of a region's first visit.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct EulerPos(u32);

/// Nesting depth in the laminar region tree (`0` = `RegionIdx::None`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
struct EulerDepth(u32);

/// Leaf count of the bottom-up Euler-tour segment tree.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct SegTreeLen(usize);

/// Euler-tour query cursor index.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
struct EulerCursor(usize);

/// Dense index into `ReachabilityMap::regions` for O(log N) laminar-region lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RegionIdx {
    /// No enclosing region (top-level reachable code).
    None,
    /// Index into `ReachabilityMap::regions`.
    At(RegionRawIdx),
}

/// One dead statement or nested fresh-root interval in the laminar reachability hierarchy.
#[derive(Clone, Copy)]
struct ReachRegion {
    /// Source byte span of the dead statement or fresh reachable root.
    span: Span,
    /// Reachability verdict for nodes strictly inside this region (`Lowered` = dead, `Raised` = live).
    reachable: Flag,
    /// First occurrence index of this region in the laminar Euler tour for O(log N) LCA queries.
    euler_pos: EulerPos,
}

/// Disjoint half-open source offset boundary mapping `[start, next_start)` to its tightest active region.
#[derive(Clone, Copy)]
struct ReachSegment {
    /// Inclusive starting byte offset of this segment.
    start: OxcBytePos,
    /// Tightest active region covering `[start, next_start)`.
    region: RegionIdx,
}

/// One node in the bottom-up min-depth Euler-tour segment tree for zero-parent-walk LCA queries.
#[derive(Clone, Copy)]
struct EulerEntry {
    /// Nesting depth in the laminar region tree (`0` = `RegionIdx::None`).
    depth: EulerDepth,
    /// Active region at this Euler-tour position.
    region: RegionIdx,
}

/// Return whichever `EulerEntry` has the smaller laminar nesting depth.
#[inline]
const fn min_euler(left: EulerEntry, right: EulerEntry) -> EulerEntry {
    if left.depth.0 <= right.depth.0 {
        left
    } else {
        right
    }
}

/// Saturating `SegTreeLen` -> `EulerDepth` conversion without lossy `.unwrap_or`.
#[inline]
fn stack_depth_sat(val: SegTreeLen) -> EulerDepth {
    match u32::try_from(val.0) {
        Ok(v) => EulerDepth(v),
        Err(_) => EulerDepth(u32::MAX),
    }
}

/// Saturating `SegTreeLen` -> `EulerPos` conversion without lossy `.unwrap_or`.
#[inline]
fn euler_pos_sat(val: SegTreeLen) -> EulerPos {
    match u32::try_from(val.0) {
        Ok(v) => EulerPos(v),
        Err(_) => EulerPos(u32::MAX),
    }
}

/// Sweep-line builder producing disjoint offset segments and a laminar Euler tour in one pass.
struct LaminarSweep<'a> {
    /// Sorted laminar dead/fresh-root regions whose `euler_pos` fields are populated in place.
    regions: &'a mut [ReachRegion],
    /// Stack of currently open region indices.
    stack: Vec<RegionRawIdx>,
    /// Output disjoint offset boundary segments.
    segments: &'a mut Vec<ReachSegment>,
    /// Output Euler tour sequence for bottom-up LCA construction.
    euler: Vec<EulerEntry>,
}

impl LaminarSweep<'_> {
    /// Push or overwrite the boundary segment at `start` in strictly increasing offset order.
    #[inline]
    fn push_segment(&mut self, start: OxcBytePos, region: RegionIdx) {
        if let Some(last) = self.segments.last_mut()
            && last.start == start
        {
            last.region = region;
            return;
        }
        self.segments.push(ReachSegment { start, region });
    }

    /// Pop all active regions ending at or before `offset`, emitting segment boundaries and Euler exits.
    fn close_ended_regions(&mut self, offset: OxcBytePos) {
        while let Some(&top) = self.stack.last() {
            let Ok(top_idx) = usize::try_from(top.0) else {
                break;
            };
            let Some(top_end) = self
                .regions
                .get(top_idx)
                .map(|reg| OxcBytePos(reg.span.end))
            else {
                break;
            };
            if top_end > offset {
                break;
            }
            if self.stack.pop().is_none() {
                break;
            }
            let next_region = self
                .stack
                .last()
                .copied()
                .map_or(RegionIdx::None, RegionIdx::At);
            let next_depth = stack_depth_sat(SegTreeLen(self.stack.len()));
            self.push_segment(top_end, next_region);
            self.euler.push(EulerEntry {
                depth: next_depth,
                region: next_region,
            });
        }
    }

    /// Run the single sweep across all sorted regions and return the completed Euler tour.
    fn run(mut self) -> Vec<EulerEntry> {
        self.euler.push(EulerEntry {
            depth: EulerDepth(0),
            region: RegionIdx::None,
        });
        for idx in 0..self.regions.len() {
            let Some(cur_span) = self.regions.get(idx).map(|reg| reg.span) else {
                break;
            };
            self.close_ended_regions(OxcBytePos(cur_span.start));
            if cur_span.start < cur_span.end
                && let Ok(raw) = u32::try_from(idx)
            {
                let raw_id = RegionRawIdx(raw);
                let euler_pos = euler_pos_sat(SegTreeLen(self.euler.len()));
                if let Some(slot) = self.regions.get_mut(idx) {
                    slot.euler_pos = euler_pos;
                }
                self.push_segment(OxcBytePos(cur_span.start), RegionIdx::At(raw_id));
                self.stack.push(raw_id);
                let depth = stack_depth_sat(SegTreeLen(self.stack.len()));
                self.euler.push(EulerEntry {
                    depth,
                    region: RegionIdx::At(raw_id),
                });
            }
        }
        while let Some(top) = self.stack.pop() {
            let Ok(top_idx) = usize::try_from(top.0) else {
                continue;
            };
            if let Some(top_end) = self
                .regions
                .get(top_idx)
                .map(|reg| OxcBytePos(reg.span.end))
            {
                let next_region = self
                    .stack
                    .last()
                    .copied()
                    .map_or(RegionIdx::None, RegionIdx::At);
                let next_depth = stack_depth_sat(SegTreeLen(self.stack.len()));
                self.push_segment(top_end, next_region);
                self.euler.push(EulerEntry {
                    depth: next_depth,
                    region: next_region,
                });
            }
        }
        self.euler
    }
}

/// Compact per-file reachability index populated lazily on first `FlowReachable` query.
///
/// Files with no unreachable code keep all collections empty (zero heap allocations).
pub(in super::super) struct ReachabilityMap {
    /// Arena addresses of unreachable statements for O(1) statement checks.
    unreachable_addrs: FxHashSet<Address>,
    /// Sorted laminar dead/fresh-root intervals with Euler-tour positions.
    regions: Vec<ReachRegion>,
    /// Disjoint sorted offset segments enabling O(log N) endpoint region lookup.
    segments: Vec<ReachSegment>,
    /// Flat bottom-up min-depth segment tree (`2 * segtree_len` entries) over the Euler tour.
    segtree: Vec<EulerEntry>,
    /// Number of Euler-tour leaf entries in `segtree`.
    segtree_len: SegTreeLen,
}

impl ReachabilityMap {
    /// Construct an empty reachability map with zero heap allocations.
    pub(super) fn empty() -> Self {
        Self {
            unreachable_addrs: FxHashSet::with_hasher(FxBuildHasher),
            regions: Vec::new(),
            segments: Vec::new(),
            segtree: Vec::new(),
            segtree_len: SegTreeLen(0),
        }
    }

    /// Record an unreachable statement's address and byte span.
    pub(super) fn push_dead(&mut self, addr: Address, span: Span) {
        self.unreachable_addrs.extend([addr]);
        self.regions.push(ReachRegion {
            span,
            reachable: Flag::Lowered,
            euler_pos: EulerPos(0),
        });
    }

    /// Record a freshly reachable nested root span discovered inside unreachable code.
    pub(super) fn push_fresh_root(&mut self, span: Span) {
        self.regions.push(ReachRegion {
            span,
            reachable: Flag::Raised,
            euler_pos: EulerPos(0),
        });
    }

    /// Sort regions and build flat disjoint O(log N) segment + Euler-LCA tables in one sweep.
    pub(super) fn finalize(&mut self) {
        if self.regions.is_empty() {
            return;
        }
        self.regions.sort_unstable_by(|left, right| {
            left.span
                .start
                .cmp(&right.span.start)
                .then_with(|| right.span.end.cmp(&left.span.end))
                .then_with(|| {
                    (left.reachable == Flag::Raised).cmp(&(right.reachable == Flag::Raised))
                })
        });
        self.regions
            .dedup_by(|right, left| left.span == right.span && left.reachable == right.reachable);
        let region_count = self.regions.len();
        self.segments.reserve(region_count.saturating_mul(2));
        let euler = LaminarSweep {
            regions: &mut self.regions,
            stack: Vec::with_capacity(region_count.min(64)),
            segments: &mut self.segments,
            euler: Vec::with_capacity(region_count.saturating_mul(2).saturating_add(1)),
        }
        .run();
        self.build_segtree(&euler);
    }

    /// Build the iterative bottom-up min-depth segment tree over `euler` in O(M) time and space.
    fn build_segtree(&mut self, euler: &[EulerEntry]) {
        let len = euler.len();
        self.segtree_len = SegTreeLen(len);
        let sentinel = EulerEntry {
            depth: EulerDepth(u32::MAX),
            region: RegionIdx::None,
        };
        self.segtree = vec![sentinel; len.saturating_mul(2)];
        if let Some(leaves) = self.segtree.get_mut(len..) {
            leaves.copy_from_slice(euler);
        }
        for idx in (1..len).rev() {
            let left_idx = idx.saturating_mul(2);
            let right_idx = left_idx.saturating_add(1);
            if let (Some(&left), Some(&right)) =
                (self.segtree.get(left_idx), self.segtree.get(right_idx))
                && let Some(slot) = self.segtree.get_mut(idx)
            {
                *slot = min_euler(left, right);
            }
        }
    }

    /// Look up the tightest active region covering byte `offset` in O(log M) time.
    #[inline]
    fn region_at_offset(&self, offset: OxcBytePos) -> RegionIdx {
        let pos = self.segments.partition_point(|seg| seg.start <= offset);
        pos.checked_sub(1)
            .and_then(|idx| self.segments.get(idx))
            .map_or(RegionIdx::None, |seg| seg.region)
    }

    /// Compute minimum-depth LCA region over Euler range `[left, right]` in O(log M) time.
    fn query_lca(&self, left: EulerCursor, right: EulerCursor) -> RegionIdx {
        let mut lo_idx = left.0.saturating_add(self.segtree_len.0);
        let mut hi_idx = right.0.saturating_add(self.segtree_len.0);
        let mut best = EulerEntry {
            depth: EulerDepth(u32::MAX),
            region: RegionIdx::None,
        };
        while lo_idx <= hi_idx {
            if !lo_idx.is_multiple_of(2) {
                if let Some(&entry) = self.segtree.get(lo_idx) {
                    best = min_euler(best, entry);
                }
                lo_idx = lo_idx.saturating_add(1);
            }
            if hi_idx.is_multiple_of(2) {
                if let Some(&entry) = self.segtree.get(hi_idx) {
                    best = min_euler(best, entry);
                }
                let Some(prev) = hi_idx.checked_sub(1) else {
                    break;
                };
                hi_idx = prev;
            }
            lo_idx /= 2;
            hi_idx /= 2;
        }
        best.region
    }

    /// Reachability flag of `region` (`RegionIdx::None` is always reachable).
    #[inline]
    fn flag_of(&self, region: RegionIdx) -> Result<Flag, WalkError> {
        match region {
            RegionIdx::None => Ok(Flag::Raised),
            RegionIdx::At(raw) => {
                let Ok(idx) = usize::try_from(raw.0) else {
                    return Err(WalkError::Library);
                };
                self.regions
                    .get(idx)
                    .map(|reg| reg.reachable)
                    .ok_or(WalkError::Library)
            }
        }
    }

    /// Euler-tour position of region `raw`, failing loudly if the index is invalid.
    #[inline]
    fn euler_pos_of(&self, raw: RegionRawIdx) -> Result<EulerCursor, WalkError> {
        let Ok(idx) = usize::try_from(raw.0) else {
            return Err(WalkError::Library);
        };
        let Some(reg) = self.regions.get(idx) else {
            return Err(WalkError::Library);
        };
        let Ok(pos) = usize::try_from(reg.euler_pos.0) else {
            return Err(WalkError::Library);
        };
        Ok(EulerCursor(pos))
    }

    /// Whether `kind` is reachable (`Flag::Raised`) or unreachable (`Flag::Lowered`) in strict O(log N) time.
    #[inline]
    pub(in super::super) fn is_reachable(&self, kind: AstKind<'_>) -> Result<Flag, WalkError> {
        if self.segments.is_empty() && self.unreachable_addrs.is_empty() {
            return Ok(Flag::Raised);
        }
        if self.unreachable_addrs.contains(&kind.address()) {
            return Ok(Flag::Lowered);
        }
        if self.segments.is_empty() {
            return Ok(Flag::Raised);
        }
        let span = kind.span();
        let left_reg = self.region_at_offset(OxcBytePos(span.start));
        if span.start >= span.end {
            return self.flag_of(left_reg);
        }
        let right_reg = self.region_at_offset(OxcBytePos(span.end.saturating_sub(1)));
        if left_reg == right_reg {
            return self.flag_of(left_reg);
        }
        let (RegionIdx::At(left_id), RegionIdx::At(right_id)) = (left_reg, right_reg) else {
            return Ok(Flag::Raised);
        };
        let pos_a = self.euler_pos_of(left_id)?;
        let pos_b = self.euler_pos_of(right_id)?;
        let (lo, hi) = if pos_a <= pos_b {
            (pos_a, pos_b)
        } else {
            (pos_b, pos_a)
        };
        self.flag_of(self.query_lca(lo, hi))
    }
}
