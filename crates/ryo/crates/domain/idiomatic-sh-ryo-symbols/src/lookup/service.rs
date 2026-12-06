//! Dictionary reads and frozen-body identity.

use super::interface::Lookup;
use super::types::{BodyMatch, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup, Words};
use crate::intern::types::Dictionary;
use core::hash::BuildHasher as _;
use std::sync::Arc;

/// Read the exclusive word count from its portable encoding.
#[must_use]
pub const fn count_from_le_bytes(bytes: [u8; 8]) -> TextCount {
    TextCount(u64::from_le_bytes(bytes))
}

/// Compare shared backing identity for a caller's cached translation.
#[must_use]
pub fn same(left: &FrozenDictionary, right: &FrozenDictionary) -> BodyMatch {
    if Arc::ptr_eq(&left.0, &right.0) {
        BodyMatch::Shared
    } else {
        BodyMatch::Separate
    }
}

/// Hash a spelling once for lookup and insertion.
pub(crate) fn hash(text: &[u8]) -> u64 {
    rustc_hash::FxBuildHasher.hash_one(text)
}

/// Borrow the byte range of one dense slot.
pub(crate) fn spelling<'a>(ends: &[usize], bytes: &'a [u8], index: usize) -> &'a [u8] {
    let Some(&end) = ends.get(index) else {
        return &[];
    };
    let start = index
        .checked_sub(1)
        .and_then(|previous| ends.get(previous))
        .copied()
        .unwrap_or_default();
    bytes.get(start..end).unwrap_or_default()
}

/// Look up a local slot using an already computed fingerprint.
fn find_slot(words: &Words, text: &[u8], hash: u64) -> Option<u32> {
    words
        .ordinary
        .find(hash, |&id| {
            spelling(
                &words.ends,
                &words.bytes,
                usize::try_from(id).unwrap_or(usize::MAX),
            ) == text
        })
        .copied()
}

/// Probe the shared and private indexes with one hash.
pub(crate) fn find_in_layer(words: &Dictionary, text: &[u8], hash: u64) -> TextLookup {
    let base = &words.base.0;
    if !base.ordinary.is_empty()
        && let Some(id) = find_slot(base, text, hash)
    {
        return TextLookup::Found(TextId(id));
    }
    match find_slot(&words.own, text, hash) {
        Some(own) => TextLookup::Found(TextId(
            u32::try_from(base.ends.len()).unwrap_or_default() + own,
        )),
        None => TextLookup::Missing,
    }
}

impl Lookup for FrozenDictionary {
    fn count(&self) -> TextCount {
        TextCount(u64::try_from(self.0.ends.len()).unwrap_or(u64::MAX))
    }

    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        find_slot(&self.0, text.0, hash(text.0))
            .map_or(TextLookup::Missing, |id| TextLookup::Found(TextId(id)))
    }

    fn text(&self, id: TextId) -> TextBytes<'_> {
        TextBytes(spelling(
            &self.0.ends,
            &self.0.bytes,
            usize::try_from(id.0).unwrap_or(usize::MAX),
        ))
    }
}

impl Lookup for Dictionary {
    fn count(&self) -> TextCount {
        TextCount(
            u64::try_from(self.base.0.ends.len()).unwrap_or(u64::MAX)
                + u64::try_from(self.own.ends.len()).unwrap_or(u64::MAX),
        )
    }

    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        find_in_layer(self, text.0, hash(text.0))
    }

    fn text(&self, id: TextId) -> TextBytes<'_> {
        let Some(own) = usize::try_from(id.0)
            .unwrap_or(usize::MAX)
            .checked_sub(self.base.0.ends.len())
        else {
            return self.base.text(id);
        };
        TextBytes(spelling(&self.own.ends, &self.own.bytes, own))
    }
}
