//! Inline-first explicit branch stack operations for `TrieFrameStack`.

use super::super::constants::OVERFLOW_STACK_RETAIN_CAP;
use super::super::types::{FrameSlot, PoppedFrame, TrieFrame, TrieFrameStack};

impl<Node> TrieFrameStack<Node>
where
    Node: Copy,
{
    /// Push a deferred trie branch frame onto the stack.
    #[inline]
    pub(super) fn push(&mut self, frame: TrieFrame<Node>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = FrameSlot::Frame(frame);
            self.inline_len.0 += 1;
        } else {
            self.overflow.push(frame);
        }
    }

    /// Pop the top deferred trie branch frame from the stack.
    #[inline]
    pub(super) fn pop(&mut self) -> PoppedFrame<Node> {
        if self.inline_len.0 == 0 {
            debug_assert!(
                self.overflow.is_empty(),
                "overflow stack must be empty when inline stack is empty"
            );
            return PoppedFrame::Empty;
        }
        if let Some(frame) = self.overflow.pop() {
            return PoppedFrame::Frame(frame);
        }
        self.inline_len.0 -= 1;
        match self.inline.get(self.inline_len.0).copied() {
            Some(FrameSlot::Frame(frame)) => PoppedFrame::Frame(frame),
            Some(FrameSlot::Empty) | None => PoppedFrame::Empty,
        }
    }

    /// Reset all deferred frames while bounding retained overflow capacity.
    #[inline]
    pub(super) fn reset(&mut self) {
        self.inline_len.0 = 0;
        self.overflow.clear();
        if self.overflow.capacity() > OVERFLOW_STACK_RETAIN_CAP {
            self.overflow.shrink_to(OVERFLOW_STACK_RETAIN_CAP);
        }
    }
}
