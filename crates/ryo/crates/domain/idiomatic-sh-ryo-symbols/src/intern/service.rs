//! Allocate and preserve text IDs across file layers and worker snapshots.
use super::interface::Intern;
use super::types::{Dictionary, SlotOperation};
use crate::lookup::interface::Lookup as _;
use crate::lookup::service::{addressed_part, find_in_layer, hash, span_bytes, spelling};
use crate::lookup::types::{
    FrozenDictionary, SpellingEnd, SymbolAddress, SymbolPart, SymbolPartNumber, SymbolSlots,
    SymbolSnapshot, TextBytes, TextCount, TextId, TextLookup,
};
use hashbrown::HashTable;
use std::sync::Arc;

/// Start an empty layer sharing all of the base's word IDs.
#[must_use = "intern new spellings in the returned writable layer"]
pub fn layer(base: &FrozenDictionary) -> Dictionary {
    Dictionary {
        base: base.clone(),
        prefix: base.clone(),
        own: Arc::default(),
    }
}

/// Borrow the immutable base of a file layer.
#[must_use = "read the returned base to inspect the IDs this layer keeps when cleared"]
pub const fn base(dictionary: &Dictionary) -> &FrozenDictionary {
    &dictionary.base
}

/// Forget worker additions. Unshared buffers retain their allocation for the next file.
pub fn clear(dictionary: &mut Dictionary) {
    dictionary.prefix.clone_from(&dictionary.base);
    if let Some(slots) = Arc::get_mut(&mut dictionary.own) {
        slots.ordinary.clear();
        slots.ends.clear();
        slots.bytes.0.clear();
    } else {
        dictionary.own = Arc::default();
    }
}

/// Open a worker with the original IDs and an independent, initially empty write suffix.
#[must_use = "use the returned dictionary for independent worker writes"]
pub fn seeded(words: &FrozenDictionary) -> Dictionary {
    Dictionary {
        base: FrozenDictionary::default(),
        prefix: words.clone(),
        own: Arc::default(),
    }
}

/// Retain immutable spelling bytes and reserved slots while allowing subsequent independent mutation.
#[must_use = "keep the snapshot to read these IDs after the writable dictionary changes"]
pub fn share(dictionary: &Dictionary) -> FrozenDictionary {
    snapshot(&dictionary.prefix, Arc::clone(&dictionary.own))
}

/// Finalize the file. A live snapshot keeps its byte buffers at the same addresses.
#[must_use = "freezing consumes the dictionary, so keep the returned snapshot to read its IDs"]
pub fn freeze(dictionary: Dictionary) -> FrozenDictionary {
    snapshot(&dictionary.prefix, dictionary.own)
}

/// A layered snapshot builds one lookup index over shared packed segments. An additional
/// layer never introduces a chain of hash probes or a chain of recursive reads.
fn snapshot(prefix: &FrozenDictionary, own: Arc<SymbolSlots>) -> FrozenDictionary {
    if own.ends.is_empty() {
        return prefix.clone();
    }
    let mut parts = match prefix.0.as_ref() {
        SymbolSnapshot::Empty => return FrozenDictionary(Arc::new(SymbolSnapshot::Packed(own))),
        SymbolSnapshot::Packed(slots) => vec![SymbolPart {
            first: TextId(0),
            slots: Arc::clone(slots),
        }],
        SymbolSnapshot::Joined { parts, .. } => parts.clone(),
    };
    let start = prefix.count().0;
    let count = TextCount(start + u64::try_from(own.ends.len()).unwrap_or(u64::MAX));
    parts.push(SymbolPart {
        first: TextId(u32::try_from(start).unwrap_or_default()),
        slots: own,
    });
    let capacity = parts.iter().map(|part| part.slots.ordinary.len()).sum();
    let mut ordinary = HashTable::with_capacity(capacity);
    let fingerprint = |address: &SymbolAddress| {
        hash(spelling(
            &addressed_part(&parts, address.part).slots,
            address.slot,
        ))
        .0
    };
    for (number, part) in parts.iter().enumerate() {
        for &slot in &part.slots.ordinary {
            let address = SymbolAddress {
                part: SymbolPartNumber(number),
                slot,
            };
            let _entry = ordinary.insert_unique(fingerprint(&address), address, fingerprint);
        }
    }
    FrozenDictionary(Arc::new(SymbolSnapshot::Joined {
        parts,
        ordinary,
        count,
    }))
}

/// Check the combined slot number before mutating any buffer.
#[expect(
    clippy::panic,
    reason = "the public interning and reservation contracts require distinct capacity errors before a buffer changes"
)]
pub(super) fn checked_id(prefix: TextCount, suffix: TextCount, operation: SlotOperation) -> TextId {
    match u32::try_from(prefix.0.saturating_add(suffix.0)) {
        Ok(id) => TextId(id),
        Err(error) => match operation {
            SlotOperation::Intern => panic!("word ID: {error:?}"),
            SlotOperation::Reserve => panic!("word id: {error:?}"),
        },
    }
}

/// Append one spelling without changing its ordinary membership.
fn append(words: &mut SymbolSlots, text: TextBytes<'_>) {
    words.bytes.0.extend_from_slice(text.0);
    words.ends.push(SpellingEnd(words.bytes.0.len()));
}

impl Intern for Dictionary {
    fn intern(&mut self, text: TextBytes<'_>) -> TextId {
        let fingerprint = hash(text);
        if let TextLookup::Found(id) = find_in_layer(self, text, fingerprint) {
            return id;
        }
        let own = TextCount(u64::try_from(self.own.ends.len()).unwrap_or(u64::MAX));
        let id = checked_id(self.prefix.count(), own, SlotOperation::Intern);
        let slots = Arc::make_mut(&mut self.own);
        append(slots, text);
        let SymbolSlots {
            bytes,
            ends,
            ordinary,
        } = slots;
        let _entry = ordinary.insert_unique(
            fingerprint.0,
            TextId(u32::try_from(own.0).unwrap_or_default()),
            |slot| hash(span_bytes(bytes, ends, *slot)).0,
        );
        id
    }

    fn reserve(&mut self, text: TextBytes<'_>) -> TextId {
        let own = TextCount(u64::try_from(self.own.ends.len()).unwrap_or(u64::MAX));
        let id = checked_id(self.prefix.count(), own, SlotOperation::Reserve);
        append(Arc::make_mut(&mut self.own), text);
        id
    }

    fn intern_all<B, E>(
        &mut self,
        words: impl IntoIterator<Item = Result<B, E>>,
        mut emit: impl FnMut(TextId),
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        for word in words {
            emit(self.intern(word?.as_ref().into()));
        }
        Ok(())
    }
}
