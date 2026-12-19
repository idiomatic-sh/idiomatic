//! Worker-bound lossless event writing and UTF-8 slicing.

use super::interface::SourceTreesServicePort;
use super::types::{Lossless, ReadableText};
use crate::author::concepts::builders::interface::BuildersServicePort;

use crate::author::concepts::element_reads::types::TableBuilder;
use crate::author::types::ByteSlice;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_table::table::types::{NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
/// Lossless event worker and its selected gap tokenizer.
pub(super) struct SourceTreesService<I, B, G> {
    /// Worker recorder.
    instruments: I,
    /// Writer for structural events.
    builders: B,
    /// Provider tokenization for gaps between events.
    gap: G,
}
impl<I: Instruments, B: BuildersServicePort, G: FnMut(&mut TableBuilder<'_>, Offset, Offset)>
    SourceTreesService<I, B, G>
{
    /// Bind the event builder and gap policy for lossless writes.
    pub(super) const fn new(instruments: I, builders: B, gap: G) -> Self {
        Self {
            instruments,
            builders,
            gap,
        }
    }
}
impl<I: Instruments, B: BuildersServicePort, G: FnMut(&mut TableBuilder<'_>, Offset, Offset)>
    SourceTreesServicePort for SourceTreesService<I, B, G>
{
    fn fill_to(&mut self, tree: &mut Lossless<'_, '_>, to: Offset) {
        let current = tree.end;
        if to > current {
            (self.gap)(tree.builder, current, to);
            tree.end = to;
        }
    }

    fn lossless_decoded_token(
        &mut self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        decoded: NameText<'_>,
    ) {
        self.fill_to(tree, start);
        let clamped_start = start.max(tree.end);
        let clamped_end = end.max(clamped_start);
        self.builders
            .decoded_token(tree.builder, kind, clamped_start, clamped_end, decoded);
        tree.end = clamped_end;
    }

    fn lossless_enter(&mut self, tree: &mut Lossless<'_, '_>, kind: KindBits, start: Offset) {
        self.fill_to(tree, start);
        let at = start.max(tree.end);
        self.builders.enter_node(tree.builder, kind, at);
    }

    fn lossless_leave(&mut self, tree: &mut Lossless<'_, '_>, end: Offset) {
        self.fill_to(tree, end);
        let at = end.max(tree.end);
        self.builders.leave_node(tree.builder, at);
    }

    fn lossless_token(
        &mut self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
    ) {
        self.fill_to(tree, start);
        let clamped_start = start.max(tree.end);
        let clamped_end = end.max(clamped_start);
        self.builders
            .token(tree.builder, kind, clamped_start, clamped_end);
        tree.end = clamped_end;
    }

    fn readable_text<'b>(&self, bytes: ByteSlice<'b>) -> ReadableText<'b> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ReadPrefix));
        let raw = <&[u8]>::from(bytes);
        let text = raw
            .utf8_chunks()
            .next()
            .map_or_else(Default::default, |chunk| chunk.valid());
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Bytes),
                value: CountAmount::from(
                    u64::try_from(<&[u8]>::from(bytes).len()).unwrap_or(u64::MAX),
                ),
            }],
        );
        ReadableText(NameText::from(text))
    }

    fn lossless<'b, 'w>(
        &self,
        builder: &'b mut TableBuilder<'w>,
        start: Offset,
    ) -> Lossless<'b, 'w> {
        Lossless {
            builder,
            end: start,
        }
    }
}
