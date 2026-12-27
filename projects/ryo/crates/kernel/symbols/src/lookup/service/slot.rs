//! Hash-table slot probing and packed spelling slice access for [`SymbolSlots`].

use super::super::types::{
    InlineSpelling, OrdinaryIndex, SpellingHash, SymbolSlots, TextBytes, TextId, TextLookup,
};

/// Borrow a byte range within one packed segment.
pub(super) fn spelling(words: &SymbolSlots, slot: TextId) -> TextBytes<'_> {
    TextBytes::from(&words.bytes[(&words.boundaries, slot)])
}

/// Probe immutable or writable ordinary membership without chasing an ID for a second span lookup.
#[inline]
pub(super) fn find_slot(
    words: &SymbolSlots,
    text: TextBytes<'_>,
    hash: SpellingHash,
) -> TextLookup {
    let raw_text = <&[u8]>::from(text);
    let wide = match &words.ordinary {
        OrdinaryIndex::Compact(index) => {
            return index
                .find(hash.0, |entry| {
                    let len = usize::from(entry.length.0);
                    let start = usize::from(entry.offset.0);
                    len == raw_text.len() && words.bytes.0.get(start..start + len) == Some(raw_text)
                })
                .map_or(TextLookup::Missing, |entry| {
                    TextLookup::Found(TextId::from(u32::from(entry.slot.0)))
                });
        }
        OrdinaryIndex::Wide(index) => index,
    };
    let size = u32::try_from(raw_text.len()).unwrap_or(u32::MAX);
    if let InlineSpelling::Inline(key) = InlineSpelling::from(text) {
        return wide
            .find(hash.0, |entry| {
                entry.length.0 == size && entry.key_or_offset == key
            })
            .map_or(TextLookup::Missing, |entry| TextLookup::Found(entry.slot));
    }
    if size <= 16 {
        let (Some(head), Some(tail)) = (raw_text.first_chunk::<8>(), raw_text.last_chunk::<8>())
        else {
            return TextLookup::Missing;
        };
        return wide
            .find(hash.0, |entry| {
                if entry.length.0 != size {
                    return false;
                }
                let start = usize::try_from(entry.key_or_offset.0).unwrap_or(usize::MAX);
                words
                    .bytes
                    .0
                    .get(start..start.saturating_add(raw_text.len()))
                    .is_some_and(|bytes| {
                        bytes.first_chunk::<8>() == Some(head)
                            && bytes.last_chunk::<8>() == Some(tail)
                    })
            })
            .map_or(TextLookup::Missing, |entry| TextLookup::Found(entry.slot));
    }
    if size <= 32 {
        let (Some(head), Some(tail)) = (raw_text.first_chunk::<16>(), raw_text.last_chunk::<16>())
        else {
            return TextLookup::Missing;
        };
        return wide
            .find(hash.0, |entry| {
                if entry.length.0 != size {
                    return false;
                }
                let start = usize::try_from(entry.key_or_offset.0).unwrap_or(usize::MAX);
                words
                    .bytes
                    .0
                    .get(start..start.saturating_add(raw_text.len()))
                    .is_some_and(|bytes| {
                        bytes.first_chunk::<16>() == Some(head)
                            && bytes.last_chunk::<16>() == Some(tail)
                    })
            })
            .map_or(TextLookup::Missing, |entry| TextLookup::Found(entry.slot));
    }
    wide.find(hash.0, |entry| {
        if entry.length.0 != size {
            return false;
        }
        if size == u32::MAX {
            return spelling(words, entry.slot) == text;
        }
        let start = usize::try_from(entry.key_or_offset.0).unwrap_or(usize::MAX);
        words
            .bytes
            .0
            .get(start..start.saturating_add(raw_text.len()))
            == Some(raw_text)
    })
    .map_or(TextLookup::Missing, |entry| TextLookup::Found(entry.slot))
}
