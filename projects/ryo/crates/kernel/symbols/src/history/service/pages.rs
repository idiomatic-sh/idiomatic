//! Radix membership page construction, iterative splitting, and collision-chain updates.

use super::super::types::{BranchDigit, EdgeUpdate, HashShift, PageWrite, VisibleRecord};
use super::UNBOUNDED;
use crate::lookup::types::{
    BucketLink, CollisionId, CollisionLink, EdgeTarget, HashPage, HashedSlot, MembershipEdge,
    PageNode, SpellingHash, VisibleSlots, WordMeta, WriterFamily,
};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

/// Allocate an empty write-once leaf for this continuation.
fn new_page(writer: WriterFamily) -> HashPage {
    HashPage {
        writer,
        words: std::array::from_fn(|_| OnceLock::new()),
        overflow: OnceLock::new(),
        buckets: std::array::from_fn(|_| AtomicU8::default()),
        used: AtomicU8::default(),
    }
}

/// Publish an unbounded edge over a newly owned page.
fn bound_node(node: PageNode) -> MembershipEdge {
    MembershipEdge {
        ceiling: UNBOUNDED,
        node: EdgeTarget::Node(Arc::new(node)),
    }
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
    let page = new_page(writer);
    for entry in words {
        assert_eq!(
            put_cell(&page, entry),
            PageWrite::Stored,
            "fresh page has room"
        );
    }
    bound_node(PageNode::Bucket(Box::new(page)))
}

/// Partition entries into sixteen nibble buckets at `shift`.
fn partition_by_digit(words: Vec<HashedSlot>, shift: HashShift) -> Box<[Vec<HashedSlot>; 16]> {
    let mut groups: Box<[Vec<HashedSlot>; 16]> = Box::new(std::array::from_fn(|_| Vec::new()));
    for entry in words {
        if let Some(group) = groups.get_mut(branch_digit(entry.hash, shift).0) {
            group.push(entry);
        }
    }
    groups
}

/// Next step when splitting one group of hashed entries.
enum SplitStep {
    /// Leaf or collision edge ready to attach.
    Edge(MembershipEdge),
    /// Mixed entries partitioned by the next nibble.
    Branch(Box<[Vec<HashedSlot>; 16]>),
}

/// Classify a group as a leaf, collision chain, or further radix split.
fn classify_group(words: Vec<HashedSlot>, shift: HashShift, writer: WriterFamily) -> SplitStep {
    if words.len() <= 16 {
        return SplitStep::Edge(filled_page(words, writer));
    }
    if let Some((first, rest)) = words.split_first()
        && rest.iter().all(|entry| entry.hash == first.hash)
    {
        return SplitStep::Edge(collision_node(*first, rest));
    }
    SplitStep::Branch(partition_by_digit(words, shift))
}

/// Pending branch frame on the iterative split stack.
struct SplitFrame {
    /// Completed child edges for this branch level.
    children: Box<[MembershipEdge; 16]>,
    /// Remaining nibble groups at this level.
    groups: Box<[Vec<HashedSlot>; 16]>,
    /// Next nibble index to process.
    digit: usize,
    /// Bit shift for this branch level.
    shift: HashShift,
}

/// Split mixed hashes by the next nibble and preserve full-hash collision chains.
fn split_pages(words: Vec<HashedSlot>, shift: HashShift, writer: WriterFamily) -> MembershipEdge {
    let groups = match classify_group(words, shift, writer) {
        SplitStep::Edge(edge) => return edge,
        SplitStep::Branch(groups) => groups,
    };
    let mut stack = vec![SplitFrame {
        children: Box::new(std::array::from_fn(|_| MembershipEdge::empty())),
        groups,
        digit: 0,
        shift,
    }];
    while let Some(frame) = stack.last_mut() {
        let Some(slot) = frame.groups.get_mut(frame.digit) else {
            let Some(done) = stack.pop() else {
                break;
            };
            let branch = bound_node(PageNode::Branch(done.children));
            let Some(parent) = stack.last_mut() else {
                return branch;
            };
            if let Some(child_slot) = parent.children.get_mut(parent.digit - 1) {
                *child_slot = branch;
            }
            continue;
        };
        let digit = frame.digit;
        frame.digit += 1;
        let group = std::mem::take(slot);
        if group.is_empty() {
            continue;
        }
        let next_shift = HashShift(frame.shift.0 + 4);
        match classify_group(group, next_shift, writer) {
            SplitStep::Edge(edge) => {
                if let Some(child_slot) = frame.children.get_mut(digit) {
                    *child_slot = edge;
                }
            }
            SplitStep::Branch(subgroups) => {
                stack.push(SplitFrame {
                    children: Box::new(std::array::from_fn(|_| MembershipEdge::empty())),
                    groups: subgroups,
                    digit: 0,
                    shift: next_shift,
                });
            }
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

/// Clone a branch, clamp inherited ceilings, and install `replacement` at `digit`.
fn rebuild_branch(
    children: &[MembershipEdge; 16],
    ceiling: VisibleSlots,
    digit: BranchDigit,
    replacement: MembershipEdge,
) -> MembershipEdge {
    let mut next = Box::new(children.clone());
    if ceiling != UNBOUNDED {
        for child in next.as_mut() {
            child.ceiling = child.ceiling.min(ceiling);
        }
    }
    if let Some(slot_edge) = next.get_mut(digit.0) {
        *slot_edge = replacement;
    }
    bound_node(PageNode::Branch(next))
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
    bound_node(PageNode::Collision {
        hash: first.hash,
        ids,
    })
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
    bound_node(PageNode::Collision { hash, ids })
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
    let mut old = bound_node(PageNode::Collision {
        hash,
        ids: Arc::clone(older),
    });
    old.ceiling = limit;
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
    let mut current = bound_node(PageNode::Branch(Box::new(leaf_children)));
    for &digit in shared.get(..shared_len).unwrap_or_default().iter().rev() {
        let mut children = std::array::from_fn(|_| MembershipEdge::empty());
        if let Some(slot) = children.get_mut(digit.0) {
            *slot = current;
        }
        current = bound_node(PageNode::Branch(Box::new(children)));
    }
    current
}

/// Extend an owned leaf in place; a split or inherited edge returns its replacement.
pub(super) fn add_to_page(
    edge: &MembershipEdge,
    inherited: VisibleSlots,
    shift: HashShift,
    writer: WriterFamily,
    entry: HashedSlot,
) -> EdgeUpdate {
    let mut path: Vec<(&[MembershipEdge; 16], VisibleSlots, BranchDigit)> = Vec::new();
    let mut cur_edge = edge;
    let mut ceiling = inherited;
    let mut cur_shift = shift;
    let mut replacement = loop {
        ceiling = ceiling.min(cur_edge.ceiling);
        let EdgeTarget::Node(target) = &cur_edge.node else {
            break filled_page([entry], writer);
        };
        match target.as_ref() {
            PageNode::Bucket(page) => {
                if ceiling == UNBOUNDED
                    && page.writer == writer
                    && put_cell(page, entry) == PageWrite::Stored
                {
                    return EdgeUpdate::InPlace;
                }
                let entries = collect_bucket_entries(page, ceiling, entry);
                break split_pages(entries, cur_shift, writer);
            }
            PageNode::Branch(children) => {
                let digit = branch_digit(entry.hash, cur_shift);
                let Some(child_edge) = children.get(digit.0) else {
                    return EdgeUpdate::InPlace;
                };
                path.push((children.as_ref(), ceiling, digit));
                cur_edge = child_edge;
                cur_shift = HashShift(cur_shift.0 + 4);
            }
            PageNode::Collision { hash, ids } => {
                if *hash == entry.hash {
                    break extend_collision(*hash, ids, ceiling, entry);
                }
                break branch_diverged_collision(*hash, ids, ceiling, cur_shift, writer, entry);
            }
        }
    };
    while let Some((children, level_ceiling, digit)) = path.pop() {
        replacement = rebuild_branch(children, level_ceiling, digit, replacement);
    }
    EdgeUpdate::Replaced(replacement)
}
