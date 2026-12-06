//! Dictionary reads and frozen-body identity.
use super::interface::Lookup;
use super::types::{
    BodyMatch, EncodedTextCount, FrozenDictionary, PackedSpellings, RunIndex, SpellingEnd,
    SpellingHash, SymbolPart, SymbolPartNumber, SymbolSlots, SymbolSnapshot, TextBytes, TextCount,
    TextId, TextLookup,
};
use crate::intern::types::Dictionary;
use core::hash::BuildHasher as _;
use std::sync::Arc;

/// Read the exclusive word count from its portable encoding.
#[must_use = "use the decoded count as the exclusive upper bound on word IDs"]
pub const fn count_from_le_bytes(bytes: EncodedTextCount) -> TextCount {
    TextCount(u64::from_le_bytes(bytes))
}

/// Compare shared backing identity for a caller's cached translation.
#[must_use = "check for BodyMatch::Shared before reusing a translation tied to the first snapshot"]
pub fn same(left: &FrozenDictionary, right: &FrozenDictionary) -> BodyMatch {
    if Arc::ptr_eq(&left.0, &right.0) {
        BodyMatch::Shared
    } else {
        BodyMatch::Separate
    }
}

/// Hash a spelling once for lookup and insertion.
pub(crate) fn hash(text: TextBytes<'_>) -> SpellingHash {
    SpellingHash(rustc_hash::FxBuildHasher.hash_one(text.0))
}

/// Borrow a byte range within one packed segment.
pub(crate) fn spelling(words: &SymbolSlots, slot: TextId) -> TextBytes<'_> {
    span_bytes(&words.bytes, &words.ends, slot)
}

/// Borrow an addressable spelling from the packed bytes and their exclusive ends.
pub(crate) fn span_bytes<'a>(
    bytes: &'a PackedSpellings,
    ends: &[SpellingEnd],
    slot: TextId,
) -> TextBytes<'a> {
    let index = usize::try_from(slot.0).unwrap_or(usize::MAX);
    let Some(end) = ends.get(index) else {
        return TextBytes(&[]);
    };
    let start = index
        .checked_sub(1)
        .and_then(|previous| ends.get(previous))
        .map_or(0, |previous_end| previous_end.0);
    TextBytes(bytes.0.get(start..end.0).unwrap_or_default())
}

/// Addresses in the joined index are constructed only from the accompanying part inventory.
#[expect(
    clippy::indexing_slicing,
    reason = "every stored part address comes from enumerating this frozen part slice"
)]
pub(crate) fn addressed_part(parts: &[SymbolPart], number: SymbolPartNumber) -> &SymbolPart {
    &parts[number.0]
}

/// Probe one ordinary index without rehashing the input.
fn find_slot(words: &SymbolSlots, text: TextBytes<'_>, hash: SpellingHash) -> Option<TextId> {
    words
        .ordinary
        .find(hash.0, |&slot| spelling(words, slot) == text)
        .copied()
}

/// Search the immutable prefix using its own index.
fn find_frozen(
    words: &FrozenDictionary,
    text: TextBytes<'_>,
    hash: SpellingHash,
) -> Option<TextId> {
    match words.0.as_ref() {
        SymbolSnapshot::Empty => None,
        SymbolSnapshot::Packed(slots) => find_slot(slots, text, hash),
        SymbolSnapshot::Runs {
            seed, runs, tail, ..
        } => {
            let prefix_match = seed.iter().chain(runs).find_map(|run| match &run.index {
                RunIndex::Packed(slots) => {
                    find_slot(slots, text, hash).map(|id| TextId(run.first.0 + id.0))
                }
                RunIndex::Merged(index) => index
                    .ordinary
                    .find(hash.0, |address| {
                        spelling(
                            &addressed_part(&index.parts, address.part).slots,
                            address.slot,
                        ) == text
                    })
                    .map(|address| {
                        TextId(addressed_part(&index.parts, address.part).first.0 + address.slot.0)
                    }),
            });
            prefix_match.or_else(|| {
                find_slot(&tail.slots, text, hash).map(|slot| TextId(tail.first.0 + slot.0))
            })
        }
    }
}

/// Probe the read prefix and write suffix using one fingerprint.
pub(crate) fn find_in_layer(
    words: &Dictionary,
    text: TextBytes<'_>,
    hash: SpellingHash,
) -> TextLookup {
    if let Some(id) = find_frozen(&words.prefix, text, hash) {
        return TextLookup::Found(id);
    }
    find_slot(&words.own, text, hash).map_or(TextLookup::Missing, |slot| {
        TextLookup::Found(TextId(
            u32::try_from(words.prefix.count().0).unwrap_or_default() + slot.0,
        ))
    })
}

impl Lookup for FrozenDictionary {
    fn count(&self) -> TextCount {
        match self.0.as_ref() {
            SymbolSnapshot::Empty => TextCount(0),
            SymbolSnapshot::Packed(slots) => {
                TextCount(u64::try_from(slots.ends.len()).unwrap_or(u64::MAX))
            }
            SymbolSnapshot::Runs { count, .. } => *count,
        }
    }

    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        find_frozen(self, text, hash(text)).map_or(TextLookup::Missing, TextLookup::Found)
    }

    fn text(&self, id: TextId) -> TextBytes<'_> {
        match self.0.as_ref() {
            SymbolSnapshot::Empty => TextBytes(&[]),
            SymbolSnapshot::Packed(slots) => spelling(slots, id),
            SymbolSnapshot::Runs {
                seed, runs, tail, ..
            } => {
                if let Some(local) = id.0.checked_sub(tail.first.0) {
                    return spelling(&tail.slots, TextId(local));
                }
                let end = runs.partition_point(|run| run.first.0 <= id.0);
                let Some(run) = end
                    .checked_sub(1)
                    .and_then(|n| runs.get(n))
                    .or(seed.as_ref())
                else {
                    return TextBytes(&[]);
                };
                match &run.index {
                    RunIndex::Packed(slots) => spelling(slots, TextId(id.0 - run.first.0)),
                    RunIndex::Merged(index) => {
                        let part_end = index.parts.partition_point(|part| part.first.0 <= id.0);
                        let Some(part) = part_end.checked_sub(1).and_then(|n| index.parts.get(n))
                        else {
                            return TextBytes(&[]);
                        };
                        spelling(&part.slots, TextId(id.0 - part.first.0))
                    }
                }
            }
        }
    }
}

impl Lookup for Dictionary {
    fn count(&self) -> TextCount {
        TextCount(self.prefix.count().0 + u64::try_from(self.own.ends.len()).unwrap_or(u64::MAX))
    }
    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        find_in_layer(self, text, hash(text))
    }
    fn text(&self, id: TextId) -> TextBytes<'_> {
        let Some(local) = u64::from(id.0).checked_sub(self.prefix.count().0) else {
            return self.prefix.text(id);
        };
        spelling(&self.own, TextId(u32::try_from(local).unwrap_or_default()))
    }
}
