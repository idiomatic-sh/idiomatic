//! Stateless service implementing `Trees` lossless event writing and UTF-8 slicing.

use super::interface::Trees;
use super::types::{Lossless, ReadableText};
use crate::author::concepts::builders::interface::Builders as _;
use crate::author::concepts::builders::service::BuildersService;
use crate::author::concepts::element_reads::types::TableBuilder;
use crate::author::types::ByteSlice;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_table::table::types::{NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::borrow::Cow;

impl<'b, 'w> Lossless<'b, 'w> {
    /// Creates a `Lossless` cursor starting at byte offset `start`.
    #[inline]
    pub(super) const fn new(builder: &'b mut TableBuilder<'w>, start: Offset) -> Self {
        Self {
            builder,
            end: start,
        }
    }

    /// Returns the exclusive ending offset reached so far.
    #[inline]
    pub(super) const fn end(&self) -> Offset {
        self.end
    }

    /// Updates the exclusive ending offset reached so far.
    #[inline]
    pub(super) const fn set_end(&mut self, end: Offset) {
        self.end = end;
    }

    /// Borrows the underlying `TableBuilder` mutably.
    #[inline]
    pub(super) const fn builder_mut(&mut self) -> &mut TableBuilder<'w> {
        self.builder
    }
}

/// Writes lossless parser events and reads the UTF-8 prefix of an existing buffer.
/// Use [`SourceTextService`] to count source requests and bytes on the initial read.
#[derive(Clone, Copy, Debug, Default)]
pub struct LosslessTreesService;

impl Trees for LosslessTreesService {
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
        let text = raw
            .utf8_chunks()
            .next()
            .map_or_else(Default::default, |chunk| chunk.valid());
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

/// Binds the requesting parser’s worker to its source-buffer reader.
#[derive(Debug)]
pub struct SourceTextService<'i, I: Instruments> {
    /// Records each source request, including a zero-byte file.
    instruments: Cow<'i, I>,
}

impl<'i, I: Instruments> SourceTextService<'i, I> {
    /// Borrow the kit of the parser receiving this source.
    #[must_use = "use the bound service to read source text"]
    pub fn new(instruments: &'i I) -> Self {
        Self {
            instruments: Cow::Borrowed(instruments),
        }
    }
}

impl<I: Instruments> SourceTextService<'static, I> {
    /// Keep the linked kit in a reader that lives across file visits.
    #[must_use = "use the bound service to read source text"]
    pub fn owned(instruments: I) -> Self {
        Self {
            instruments: Cow::Owned(instruments),
        }
    }
}

impl<I: Instruments> Trees for SourceTextService<'_, I> {
    fn readable_text<'b>(&self, bytes: ByteSlice<'b>) -> ReadableText<'b> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ReadPrefix));
        let prefix = LosslessTreesService.readable_text(bytes);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Bytes),
                value: CountAmount::from(
                    u64::try_from(<&[u8]>::from(bytes).len()).unwrap_or(u64::MAX),
                ),
            }],
        );
        prefix
    }
    fn fill_to(
        &self,
        tree: &mut Lossless<'_, '_>,
        to: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        LosslessTreesService.fill_to(tree, to, gap);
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
        LosslessTreesService.lossless_decoded_token(tree, kind, start, end, decoded, gap);
    }
    fn lossless_enter(
        &self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        LosslessTreesService.lossless_enter(tree, kind, start, gap);
    }
    fn lossless_leave(
        &self,
        tree: &mut Lossless<'_, '_>,
        end: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        LosslessTreesService.lossless_leave(tree, end, gap);
    }
    fn lossless_token(
        &self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        gap: &mut impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
    ) {
        LosslessTreesService.lossless_token(tree, kind, start, end, gap);
    }
    fn lossless<'b, 'w>(
        &self,
        builder: &'b mut TableBuilder<'w>,
        start: Offset,
    ) -> Lossless<'b, 'w> {
        LosslessTreesService.lossless(builder, start)
    }
}
