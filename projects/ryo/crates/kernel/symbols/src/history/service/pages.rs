//! Radix membership page construction, iterative splitting, and collision-chain updates.

use super::super::types::{BranchDigit, EdgeUpdate, HashShift, PageWrite, VisibleRecord};
use super::UNBOUNDED;
use crate::lookup::types::{
    BucketLink, CollisionId, CollisionLink, EdgeTarget, HashPage, HashedSlot, MembershipEdge,
    PageNode, SpellingHash, VisibleSlots, WordMeta, WriterFamily,
};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

/// Reverse the sixteen 4-bit nibbles of a 64-bit hash so radix digit 0 is most significant.
const fn reverse_nibbles(raw: u64) -> u64 {
    let swapped = raw.swap_bytes();
    ((swapped & 0x0f0f_0f0f_0f0f_0f0f) << 4) | ((swapped >> 4) & 0x0f0f_0f0f_0f0f_0f0f)
}

/// Select a branch by the next four bits of the spelling fingerprint.
pub(super) fn branch_digit(hash: SpellingHash, shift: HashShift) -> BranchDigit {
    BranchDigit(usize::from((hash.0 >> shift.0).to_le_bytes()[0] & 15))
}

/// Result of resolving a hash's high-nibble bucket head on a page.
pub(super) enum BucketSlot<'a> {
    /// Atomic chain head for this nibble.
    Slot(&'a AtomicU8),
    /// Bucket index fell out of range.
    Absent,
}

/// Locate the chain for the hash's high four bits.
pub(super) fn page_bucket(page: &HashPage, hash: SpellingHash) -> BucketSlot<'_> {
    match page.buckets.get(usize::from(hash.0.to_be_bytes()[0] >> 4)) {
        Some(slot) => BucketSlot::Slot(slot),
        None => BucketSlot::Absent,
    }
}

/// Publish exactly one membership entry before exposing the updated chain head.
fn put_cell(page: &HashPage, entry: HashedSlot) -> PageWrite {
    let used = page.used.load(Ordering::Acquire);
    let index = usize::from(used);
    let cell = page.words.get(index).or_else(|| {
        page.overflow
            .get_or_init(|| Box::new(std::array::from_fn(|_| OnceLock::new())))
            .get(index - page.words.len())
    });
    let Some(cell) = cell else {
        return PageWrite::Full;
    };
    let BucketSlot::Slot(bucket) = page_bucket(page, entry.hash) else {
        return PageWrite::Full;
    };
    if cell
        .set(WordMeta {
            hash: entry.hash,
            id: entry.id,
            older: BucketLink(bucket.load(Ordering::Acquire)),
        })
        .is_err()
    {
        return PageWrite::Full;
    }
    bucket.store(used + 1, Ordering::Release);
    page.used.store(used + 1, Ordering::Release);
    PageWrite::Stored
}

/// Fill a fresh leaf whose input already fits in its sixteen slots.
fn filled_page(
    words: impl IntoIterator<Item = HashedSlot>,
    writer: WriterFamily,
) -> MembershipEdge {
    let page = HashPage {
        writer,
        words: std::array::from_fn(|_| OnceLock::new()),
        overflow: OnceLock::new(),
        buckets: std::array::from_fn(|_| AtomicU8::default()),
        used: AtomicU8::default(),
    };
    for entry in words {
        assert_eq!(
            put_cell(&page, entry),
            PageWrite::Stored,
            "fresh page has room"
        );
    }
    MembershipEdge {
        ceiling: UNBOUNDED,
        node: EdgeTarget::Node(Arc::new(PageNode::Bucket(Box::new(page)))),
    }
}

/// Pending branch frame on the in-place iterative split stack.
struct SplitFrame {
    /// Completed child edges for this branch level.
    children: Box<[MembershipEdge; 16]>,
    /// Next entry offset within the sorted `words` buffer to assign.
    cursor: usize,
    /// Exclusive end offset of this branch's slice in `words`.
    end: usize,
    /// Nibble digit into which this frame's completed branch installs on its parent.
    parent_digit: BranchDigit,
    /// Bit shift for this branch level.
    shift: HashShift,
}

/// Split mixed hashes by the next nibble and preserve full-hash collision chains without
/// allocating per-level nibble vectors.
fn split_pages(
    mut words: Vec<HashedSlot>,
    shift: HashShift,
    writer: WriterFamily,
) -> MembershipEdge {
    if words.len() <= 16 {
        return filled_page(words, writer);
    }
    words.sort_unstable_by_key(|entry| (reverse_nibbles(entry.hash.0), entry.id));
    if let (Some(first), Some(last)) = (words.first(), words.last())
        && first.hash == last.hash
    {
        return collision_node(
            *first,
            match words.get(1..) {
                Some(rest) => rest,
                None => &[],
            },
        );
    }
    let mut stack = Vec::with_capacity(16);
    stack.push(SplitFrame {
        children: Box::new(std::array::from_fn(|_| MembershipEdge::empty())),
        cursor: 0,
        end: words.len(),
        parent_digit: BranchDigit(0),
        shift,
    });
    while let Some(frame) = stack.last_mut() {
        if frame.cursor >= frame.end {
            let Some(done) = stack.pop() else {
                break;
            };
            let branch = MembershipEdge {
                ceiling: UNBOUNDED,
                node: EdgeTarget::Node(Arc::new(PageNode::Branch(done.children))),
            };
            let Some(parent) = stack.last_mut() else {
                return branch;
            };
            if let Some(child_slot) = parent.children.get_mut(done.parent_digit.0) {
                *child_slot = branch;
            }
            continue;
        }
        let start = frame.cursor;
        let end = frame.end;
        let cur_shift = frame.shift;
        let Some(first_entry) = words.get(start) else {
            break;
        };
        let digit = branch_digit(first_entry.hash, cur_shift);
        let group_slice = match words.get(start..end) {
            Some(slice) => slice,
            None => &[],
        };
        let group_len =
            group_slice.partition_point(|entry| branch_digit(entry.hash, cur_shift).0 == digit.0);
        let group_end = start + group_len;
        frame.cursor = group_end;
        let sub = match words.get(start..group_end) {
            Some(slice) => slice,
            None => &[],
        };
        if sub.len() <= 16 {
            let leaf = filled_page(sub.iter().copied(), writer);
            if let Some(child_slot) = frame.children.get_mut(digit.0) {
                *child_slot = leaf;
            }
        } else if let (Some(first), Some(last)) = (sub.first(), sub.last())
            && first.hash == last.hash
        {
            let rest = match sub.get(1..) {
                Some(tail) => tail,
                None => &[],
            };
            let node = collision_node(*first, rest);
            if let Some(child_slot) = frame.children.get_mut(digit.0) {
                *child_slot = node;
            }
        } else {
            stack.push(SplitFrame {
                children: Box::new(std::array::from_fn(|_| MembershipEdge::empty())),
                cursor: start,
                end: group_end,
                parent_digit: digit,
                shift: HashShift(cur_shift.0 + 4),
            });
        }
    }
    MembershipEdge::empty()
}

/// Collect visible entries from a page together with the incoming slot.
fn collect_bucket_entries(
    page: &HashPage,
    ceiling: VisibleSlots,
    entry: HashedSlot,
) -> Vec<HashedSlot> {
    let mut entries = Vec::with_capacity(17);
    for cell in page.words.iter().chain(
        page.overflow
            .get()
            .into_iter()
            .flat_map(|later| later.iter()),
    ) {
        if let Some(word) = cell.get()
            && u64::from(u32::from(word.id)) < ceiling.0
        {
            entries.push(HashedSlot {
                hash: word.hash,
                id: word.id,
            });
        }
    }
    entries.push(entry);
    entries
}

/// Copy a branch via shallow `Arc::clone`, clamp inherited ceilings, and install `replacement`.
fn rebuild_branch(
    children: &[MembershipEdge; 16],
    ceiling: VisibleSlots,
    digit: BranchDigit,
    replacement: MembershipEdge,
) -> MembershipEdge {
    let mut next = Box::new(std::array::from_fn(|idx| match children.get(idx) {
        Some(child) => MembershipEdge {
            ceiling: child.ceiling.min(ceiling),
            node: match &child.node {
                EdgeTarget::Empty => EdgeTarget::Empty,
                EdgeTarget::Node(node) => EdgeTarget::Node(Arc::clone(node)),
            },
        },
        None => MembershipEdge::empty(),
    }));
    if let Some(slot_edge) = next.get_mut(digit.0) {
        *slot_edge = replacement;
    }
    MembershipEdge {
        ceiling: UNBOUNDED,
        node: EdgeTarget::Node(Arc::new(PageNode::Branch(next))),
    }
}

/// Initialize a full-hash collision group from a page's original ordinary insertion order.
fn collision_node(first: HashedSlot, rest: &[HashedSlot]) -> MembershipEdge {
    let first_id = Arc::new(CollisionId {
        id: first.id,
        older: CollisionLink::End,
        older_limit: UNBOUNDED,
    });
    let ids = rest.iter().fold(first_id, |older, entry| {
        Arc::new(CollisionId {
            id: entry.id,
            older: CollisionLink::Older(older),
            older_limit: UNBOUNDED,
        })
    });
    MembershipEdge {
        ceiling: UNBOUNDED,
        node: EdgeTarget::Node(Arc::new(PageNode::Collision {
            hash: first.hash,
            ids,
        })),
    }
}

/// Locate the newest ID visible to a fork. Existing records and spelling buffers stay shared.
pub(super) fn visible_ids(
    ids: &Arc<CollisionId>,
    ceiling: VisibleSlots,
) -> impl Iterator<Item = VisibleRecord<'_>> {
    std::iter::successors(
        Some(VisibleRecord {
            record: ids,
            limit: ceiling,
        }),
        |entry| match &entry.record.older {
            CollisionLink::End => None,
            CollisionLink::Older(older) => Some(VisibleRecord {
                record: older,
                limit: entry.limit.min(entry.record.older_limit),
            }),
        },
    )
    .filter(|entry| u64::from(u32::from(entry.record.id)) < entry.limit.0)
}

/// Extend a same-hash collision chain over its shared visible prefix.
fn extend_collision(
    hash: SpellingHash,
    head: &Arc<CollisionId>,
    ceiling: VisibleSlots,
    entry: HashedSlot,
) -> MembershipEdge {
    let visible = visible_ids(head, ceiling).next();
    let ids = Arc::new(CollisionId {
        id: entry.id,
        older: match visible {
            Some(prior) => CollisionLink::Older(Arc::clone(prior.record)),
            None => CollisionLink::End,
        },
        older_limit: visible.map_or(UNBOUNDED, |prior| prior.limit),
    });
    MembershipEdge {
        ceiling: UNBOUNDED,
        node: EdgeTarget::Node(Arc::new(PageNode::Collision { hash, ids })),
    }
}

/// Split a full-hash collision node against a distinct hash without recursion.
fn branch_diverged_collision(
    hash: SpellingHash,
    head: &Arc<CollisionId>,
    ceiling: VisibleSlots,
    shift: HashShift,
    writer: WriterFamily,
    entry: HashedSlot,
) -> MembershipEdge {
    let Some(VisibleRecord {
        record: older,
        limit,
    }) = visible_ids(head, ceiling).next()
    else {
        return filled_page([entry], writer);
    };
    let old = MembershipEdge {
        ceiling: limit,
        node: EdgeTarget::Node(Arc::new(PageNode::Collision {
            hash,
            ids: Arc::clone(older),
        })),
    };
    let mut shared = [BranchDigit(0); 16];
    let mut shared_len = 0_usize;
    let mut cur_shift = shift;
    let mut d_old = branch_digit(hash, cur_shift);
    let mut d_new = branch_digit(entry.hash, cur_shift);
    while d_old.0 == d_new.0 {
        if let Some(slot) = shared.get_mut(shared_len) {
            *slot = d_old;
            shared_len += 1;
        }
        cur_shift = HashShift(cur_shift.0 + 4);
        d_old = branch_digit(hash, cur_shift);
        d_new = branch_digit(entry.hash, cur_shift);
    }
    let mut leaf_children = std::array::from_fn(|_| MembershipEdge::empty());
    if let Some(slot) = leaf_children.get_mut(d_old.0) {
        *slot = old;
    }
    if let Some(slot) = leaf_children.get_mut(d_new.0) {
        *slot = filled_page([entry], writer);
    }
    let mut current = MembershipEdge {
        ceiling: UNBOUNDED,
        node: EdgeTarget::Node(Arc::new(PageNode::Branch(Box::new(leaf_children)))),
    };
    let prefix = match shared.get(..shared_len) {
        Some(slice) => slice,
        None => &[],
    };
    for &digit in prefix.iter().rev() {
        let mut children = std::array::from_fn(|_| MembershipEdge::empty());
        if let Some(slot) = children.get_mut(digit.0) {
            *slot = current;
        }
        current = MembershipEdge {
            ceiling: UNBOUNDED,
            node: EdgeTarget::Node(Arc::new(PageNode::Branch(Box::new(children)))),
        };
    }
    current
}

/// Terminal leaf action discovered by descending a radix membership path.
enum LeafAction<'a> {
    /// Entry inserted in place or branch slot absent.
    InPlace,
    /// Reached an empty edge; allocate a new leaf bucket.
    Empty,
    /// Bucket full or shared; split visible entries with the incoming slot.
    SplitBucket(&'a HashPage, VisibleSlots, HashShift),
    /// Append to an existing same-hash collision chain.
    ExtendCollision(SpellingHash, &'a Arc<CollisionId>, VisibleSlots),
    /// Branch a full-hash collision node against a distinct incoming hash.
    DivergeCollision(SpellingHash, &'a Arc<CollisionId>, VisibleSlots, HashShift),
}

/// Extend an owned leaf in place; a split or inherited edge returns its replacement.
pub(super) fn add_to_page(
    edge: &MembershipEdge,
    inherited: VisibleSlots,
    shift: HashShift,
    writer: WriterFamily,
    entry: HashedSlot,
) -> EdgeUpdate {
    let mut path: Vec<(&[MembershipEdge; 16], VisibleSlots, BranchDigit)> = Vec::with_capacity(16);
    let mut cur_edge = edge;
    let mut ceiling = inherited;
    let mut cur_shift = shift;
    let action = loop {
        ceiling = ceiling.min(cur_edge.ceiling);
        let EdgeTarget::Node(target) = &cur_edge.node else {
            break LeafAction::Empty;
        };
        match target.as_ref() {
            PageNode::Bucket(page) => {
                if ceiling == UNBOUNDED
                    && page.writer == writer
                    && put_cell(page, entry) == PageWrite::Stored
                {
                    break LeafAction::InPlace;
                }
                break LeafAction::SplitBucket(page, ceiling, cur_shift);
            }
            PageNode::Branch(children) => {
                let digit = branch_digit(entry.hash, cur_shift);
                let Some(child_edge) = children.get(digit.0) else {
                    break LeafAction::InPlace;
                };
                path.push((children.as_ref(), ceiling, digit));
                cur_edge = child_edge;
                cur_shift = HashShift(cur_shift.0 + 4);
            }
            PageNode::Collision { hash, ids } => {
                if *hash == entry.hash {
                    break LeafAction::ExtendCollision(*hash, ids, ceiling);
                }
                break LeafAction::DivergeCollision(*hash, ids, ceiling, cur_shift);
            }
        }
    };
    let mut replacement = match action {
        LeafAction::InPlace => return EdgeUpdate::InPlace,
        LeafAction::Empty => filled_page([entry], writer),
        LeafAction::SplitBucket(page, leaf_ceiling, leaf_shift) => {
            let entries = collect_bucket_entries(page, leaf_ceiling, entry);
            split_pages(entries, leaf_shift, writer)
        }
        LeafAction::ExtendCollision(hash, ids, leaf_ceiling) => {
            extend_collision(hash, ids, leaf_ceiling, entry)
        }
        LeafAction::DivergeCollision(hash, ids, leaf_ceiling, leaf_shift) => {
            branch_diverged_collision(hash, ids, leaf_ceiling, leaf_shift, writer, entry)
        }
    };
    while let Some((children, level_ceiling, digit)) = path.pop() {
        replacement = rebuild_branch(children, level_ceiling, digit, replacement);
    }
    EdgeUpdate::Replaced(replacement)
}
