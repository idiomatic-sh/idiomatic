//! Allocate and preserve text IDs across file layers and worker snapshots.

use super::interface::Intern;
use super::types::Dictionary;
use crate::lookup::service::{find_in_layer, hash, spelling};
use crate::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup, Words};
use std::sync::Arc;

/// Start an empty layer sharing all of the base's word IDs.
#[must_use]
pub fn layer(base: &FrozenDictionary) -> Dictionary {
    Dictionary {
        base: base.clone(),
        own: Words::default(),
    }
}

/// Borrow the immutable base of a file layer.
#[must_use]
pub const fn base(dictionary: &Dictionary) -> &FrozenDictionary {
    &dictionary.base
}

/// Forget this layer's additions and retain its storage for the next file.
pub fn clear(dictionary: &mut Dictionary) {
    dictionary.own.bytes.clear();
    dictionary.own.ends.clear();
    dictionary.own.ordinary.clear();
}

/// Start a worker with its own retained allocation for each storage buffer.
#[must_use]
pub fn seeded(base: &FrozenDictionary) -> Dictionary {
    Dictionary {
        base: FrozenDictionary::default(),
        own: (*base.0).clone(),
    }
}

/// Keep a read-only snapshot while the source dictionary remains mutable.
#[must_use]
pub fn share(dictionary: &Dictionary) -> FrozenDictionary {
    if dictionary.own.ends.is_empty() {
        return dictionary.base.clone();
    }
    let mut words = (*dictionary.base.0).clone();
    if words.ends.is_empty() {
        words = dictionary.own.clone();
    } else {
        extend(&mut words, &dictionary.own);
    }
    FrozenDictionary(Arc::new(words))
}

/// Finish a mutable layer and obtain an immutable shareable dictionary.
#[must_use]
pub fn freeze(dictionary: Dictionary) -> FrozenDictionary {
    if dictionary.own.ends.is_empty() {
        return dictionary.base;
    }
    if dictionary.base.0.ends.is_empty() {
        return FrozenDictionary(Arc::new(dictionary.own));
    }
    let mut words = Arc::unwrap_or_clone(dictionary.base.0);
    extend(&mut words, &dictionary.own);
    FrozenDictionary(Arc::new(words))
}

/// Append a complete suffix while indexing only its ordinary entries.
fn extend(base: &mut Words, own: &Words) {
    let first_byte = base.bytes.len();
    let first_slot = u32::try_from(base.ends.len()).unwrap_or_default();
    base.bytes.extend_from_slice(&own.bytes);
    base.ends
        .extend(own.ends.iter().map(|end| first_byte + end));
    for &id in &own.ordinary {
        let slot = first_slot + id;
        let hash_slot = |&key: &u32| {
            hash(spelling(
                &base.ends,
                &base.bytes,
                usize::try_from(key).unwrap_or(usize::MAX),
            ))
        };
        let _entry = base
            .ordinary
            .insert_unique(hash_slot(&slot), slot, hash_slot);
    }
}

/// Check the combined slot number before mutating any buffer.
pub(super) fn checked_id(start: u64, end: u64, message: &str) -> u32 {
    #[expect(
        clippy::expect_used,
        reason = "the dictionary contract rejects a 33-bit ID before appending bytes"
    )]
    u32::try_from(start + end).expect(message)
}

/// Append the bytes and remember their exclusive end.
fn append(words: &mut Words, spelling: &[u8]) {
    words.bytes.extend_from_slice(spelling);
    words.ends.push(words.bytes.len());
}

impl Intern for Dictionary {
    fn intern(&mut self, text: TextBytes<'_>) -> TextId {
        let fingerprint = hash(text.0);
        if let TextLookup::Found(id) = find_in_layer(self, text.0, fingerprint) {
            return id;
        }
        let own = self.own.ends.len();
        let id = checked_id(
            u64::try_from(self.base.0.ends.len()).unwrap_or(u64::MAX),
            u64::try_from(own).unwrap_or(u64::MAX),
            "word ID",
        );
        let words = &mut self.own;
        append(words, text.0);
        let _entry = words.ordinary.insert_unique(
            fingerprint,
            u32::try_from(own).unwrap_or_default(),
            |&key| {
                hash(spelling(
                    &words.ends,
                    &words.bytes,
                    usize::try_from(key).unwrap_or(usize::MAX),
                ))
            },
        );
        TextId(id)
    }

    fn reserve(&mut self, text: TextBytes<'_>) -> TextId {
        let id = checked_id(
            u64::try_from(self.base.0.ends.len()).unwrap_or(u64::MAX),
            u64::try_from(self.own.ends.len()).unwrap_or(u64::MAX),
            "word id",
        );
        append(&mut self.own, text.0);
        TextId(id)
    }
}
