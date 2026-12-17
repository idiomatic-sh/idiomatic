//! Contract for lossless gap-filled syntax tree writing and UTF-8 prefix reading.

use super::types::{Lossless, ReadableText};
use crate::author::concepts::element_reads::types::TableBuilder;
use crate::author::types::ByteSlice;
use ryo_table::table::types::{NameText, Offset};
use ryo_tree::tree_read::types::KindBits;

/// Writes a lossless syntax tree from parser events and a caller-supplied gap tokenizer.
pub trait SourceTreesServicePort {
    /// Fills any uncovered byte range up to `to` using `gap`.
    fn fill_to(&mut self, tree: &mut Lossless<'_, '_>, to: Offset);

    /// Emits a decoded token over `start..end` after filling any preceding gap via `gap`.
    fn lossless_decoded_token(
        &mut self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        decoded: NameText<'_>,
    );

    /// Opens a node of `kind` at `start` after filling any preceding gap via `gap`.
    fn lossless_enter(&mut self, tree: &mut Lossless<'_, '_>, kind: KindBits, start: Offset);

    /// Closes the innermost open node at `end` after filling any trailing gap via `gap`.
    fn lossless_leave(&mut self, tree: &mut Lossless<'_, '_>, end: Offset);

    /// Emits a token of `kind` over `start..end` after filling any preceding gap via `gap`.
    fn lossless_token(
        &mut self,
        tree: &mut Lossless<'_, '_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
    );

    /// Returns the leading valid UTF-8 slice of `bytes` up to the first invalid byte.
    fn readable_text<'b>(&self, bytes: ByteSlice<'b>) -> ReadableText<'b>;

    /// Opens a `Lossless` event cursor writing through `builder` starting at byte offset `start`.
    fn lossless<'b, 'w>(
        &self,
        builder: &'b mut TableBuilder<'w>,
        start: Offset,
    ) -> Lossless<'b, 'w>;
}
