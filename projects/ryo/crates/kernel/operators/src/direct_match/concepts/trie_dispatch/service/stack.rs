//! Inline-first explicit branch stack for `TrieDispatchReader` (zero heap allocation in common cases).

use crate::direct_match::concepts::vm_ir::schema::TrieId;
use crate::direct_match::schema::DedupGen;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

/// Inline capacity of `TrieFrameStack` before spilling to heap overflow.
const INLINE_STACK_CAP: usize = 8;

/// Maximum retained overflow capacity of `TrieFrameStack` after resetting.
const OVERFLOW_STACK_RETAIN_CAP: usize = 32;

/// How a popped `TrieFrame` updates `DispatchCursor::trail`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TrailPush {
    /// Rewind `trail.len` to `frame.trail_len` without pushing a new entry.
    None,
    /// Rewind to `frame.trail_len` and push `(frame.cur, frame.cur_facts)` as a full entry.
    PushFull,
    /// Rewind to `frame.trail_len` and push `frame.cur` with lazy facts resolution.
    PushNodeOnly,
}

/// Deferred trie branch frame stored on the explicit traversal stack.
#[derive(Clone, Copy)]
pub(super) struct TrieFrame<Node> {
    /// Syntax node active at this branch.
    pub(super) cur: Node,
    /// Cached node facts for `cur`.
    pub(super) cur_facts: NodeFacts,
    /// Target trie node identifier.
    pub(super) id: TrieId,
    /// Deduplication generation for non-capturing clauses inherited by this branch.
    pub(super) dedup_gen: DedupGen,
    /// Deduplication generation for capturing/streaming clauses inherited by this branch.
    pub(super) non_cap_dedup_gen: DedupGen,
    /// `DagTrail` watermark to restore when popping this frame.
    pub(super) trail_len: u8,
    /// Optional push applied to `DagTrail` immediately after rewinding to `trail_len`.
    pub(super) trail_push: TrailPush,
}

/// Closed inline stack slot avoiding `Option` and `unsafe`.
#[derive(Clone, Copy)]
enum FrameSlot<Node> {
    /// Unused inline slot.
    Empty,
    /// Occupied inline frame.
    Frame(TrieFrame<Node>),
}

/// Pop outcome from `TrieFrameStack`.
pub(super) enum PoppedFrame<Node> {
    /// Stack is empty.
    Empty,
    /// Top deferred branch frame.
    Frame(TrieFrame<Node>),
}

/// Inline-first explicit branch stack avoiding per-file heap allocation on branching tries.
pub(super) struct TrieFrameStack<Node> {
    /// Fixed inline stack slots covering typical branching depth with zero heap allocation.
    inline: [FrameSlot<Node>; INLINE_STACK_CAP],
    /// Number of occupied entries in `inline` (`0..=INLINE_STACK_CAP`).
    inline_len: usize,
    /// Lazy heap overflow buffer used only when depth exceeds `INLINE_STACK_CAP`.
    overflow: Vec<TrieFrame<Node>>,
}

impl<Node> TrieFrameStack<Node>
where
    Node: Copy,
{
    /// Construct an empty inline-first branch stack with zero heap allocation.
    #[inline]
    pub(super) const fn empty() -> Self {
        Self {
            inline: [FrameSlot::Empty; INLINE_STACK_CAP],
            inline_len: 0,
            overflow: Vec::new(),
        }
    }

    /// Push a deferred trie branch frame onto the stack.
    #[inline]
    pub(super) fn push(&mut self, frame: TrieFrame<Node>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len) {
            *slot = FrameSlot::Frame(frame);
            self.inline_len += 1;
        } else {
            self.overflow.push(frame);
        }
    }

    /// Pop the top deferred trie branch frame from the stack.
    #[inline]
    pub(super) fn pop(&mut self) -> PoppedFrame<Node> {
        if self.inline_len == 0 {
            debug_assert!(
                self.overflow.is_empty(),
                "overflow stack must be empty when inline stack is empty"
            );
            return PoppedFrame::Empty;
        }
        if let Some(frame) = self.overflow.pop() {
            return PoppedFrame::Frame(frame);
        }
        self.inline_len -= 1;
        match self.inline.get(self.inline_len).copied() {
            Some(FrameSlot::Frame(frame)) => PoppedFrame::Frame(frame),
            Some(FrameSlot::Empty) | None => PoppedFrame::Empty,
        }
    }

    /// Reset all deferred frames while bounding retained overflow capacity.
    #[inline]
    pub(super) fn reset(&mut self) {
        self.inline_len = 0;
        self.overflow.clear();
        if self.overflow.capacity() > OVERFLOW_STACK_RETAIN_CAP {
            self.overflow.shrink_to(OVERFLOW_STACK_RETAIN_CAP);
        }
    }
}
