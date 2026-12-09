//! Stateless service implementing `Trees` lossless event writing and UTF-8 slicing.

use super::interface::Trees;
use super::types::{Lossless, LosslessState, ReadableText};
use crate::author::concepts::builders::interface::Builders as _;
use crate::author::concepts::builders::service::BuildersService;
use crate::author::concepts::element_reads::types::TableBuilder;
use crate::author::types::ByteSlice;
use ryo_table::{NameText, Offset};
use ryo_tree::KindBits;

impl<'b, 'w> Lossless<'b, 'w> {
    /// Creates a `Lossless` cursor starting at byte offset `start`.
    #[inline]
    pub(super) fn new(builder: &'b mut TableBuilder<'w>, start: Offset) -> Self {
        Self::from(LosslessState {
            builder,
            end: start,
        })
    }

    /// Returns the exclusive ending offset reached so far.
    #[inline]
    pub(super) fn end(&self) -> Offset {
        let state: &LosslessState<'b, 'w> = self.as_ref();
        state.end
    }

    /// Updates the exclusive ending offset reached so far.
    #[inline]
    pub(super) fn set_end(&mut self, end: Offset) {
        let state: &mut LosslessState<'b, 'w> = self.as_mut();
        state.end = end;
    }

    /// Borrows the underlying `TableBuilder` mutably.
    #[inline]
    pub(super) fn builder_mut(&mut self) -> &mut TableBuilder<'w> {
        let state: &mut LosslessState<'b, 'w> = self.as_mut();
        state.builder
    }
}

/// Stateless unit service for `Trees` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct TreesService;

impl Trees for TreesService {
    fn fill_to(
        &self,
        tree: &mut Lossless<'_, '_>,
        to: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        let current = tree.end();
        if to > current {
            gap(tree.builder_mut(), current, to);
            tree.set_end(to);
        }
    }

    fn lossless_decoded_token(
        &self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        decoded: NameText<'_>,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        self.fill_to(tree, start, gap);
        let clamped_start = start.max(tree.end());
        let clamped_end = end.max(clamped_start);
        BuildersService.decoded_token(
            tree.builder_mut(),
            kind,
            clamped_start,
            clamped_end,
            decoded,
        );
        tree.set_end(clamped_end);
    }

    fn lossless_enter(
        &self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        self.fill_to(tree, start, gap);
        let at = start.max(tree.end());
        BuildersService.enter_node(tree.builder_mut(), kind, at);
    }

    fn lossless_leave(
        &self,
        tree: &mut Lossless<'_, '_>,
        end: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        self.fill_to(tree, end, gap);
        let at = end.max(tree.end());
        BuildersService.leave_node(tree.builder_mut(), at);
    }

    fn lossless_token(
        &self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        self.fill_to(tree, start, gap);
        let clamped_start = start.max(tree.end());
        let clamped_end = end.max(clamped_start);
        BuildersService.token(tree.builder_mut(), kind, clamped_start, clamped_end);
        tree.set_end(clamped_end);
    }

    fn readable_text<'b>(&self, bytes: ByteSlice<'b>) -> ReadableText<'b> {
        let raw = <&[u8]>::from(bytes);
        let text = match std::str::from_utf8(raw) {
            Ok(valid) => valid,
            Err(error) => raw
                .get(..error.valid_up_to())
                .map_or_else(Default::default, |prefix| {
                    std::str::from_utf8(prefix).unwrap_or_default()
                }),
        };
        ReadableText(NameText::from(text))
    }

    fn lossless<'b, 'w>(
        &self,
        builder: &'b mut TableBuilder<'w>,
        start: Offset,
    ) -> Lossless<'b, 'w> {
        Lossless::new(builder, start)
    }
}
