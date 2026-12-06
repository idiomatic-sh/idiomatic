//! Allocate and preserve text IDs across file layers and worker snapshots.
use super::interface::Intern;
use super::types::{Dictionary, SlotOperation};
use crate::lookup::interface::Lookup as _;
use crate::lookup::service::{find_in_layer, hash, span_bytes, spelling};
use crate::lookup::types::{
    FrozenDictionary, RunIndex, RunPostings, SpellingEnd, SymbolAddress, SymbolPart,
    SymbolPartNumber, SymbolRun, SymbolSlots, SymbolSnapshot, TextBytes, TextCount, TextId,
    TextLookup,
};
use std::sync::Arc;

/// Start an empty layer sharing all of the base's word IDs.
#[must_use = "intern new spellings in the returned writable layer"]
pub fn layer(base: &FrozenDictionary) -> Dictionary {
    Dictionary {
        base: base.clone(),
        prefix: base.clone(),
        own: Arc::default(),
        snapshot: std::sync::OnceLock::new(),
    }
}

/// Borrow the immutable base of a file layer.
#[must_use = "read the returned base to inspect the IDs this layer keeps when cleared"]
pub const fn base(dictionary: &Dictionary) -> &FrozenDictionary {
    &dictionary.base
}

/// Forget worker additions. Unshared buffers retain their allocation for the next file.
pub fn clear(dictionary: &mut Dictionary) {
    drop(dictionary.snapshot.take());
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
        snapshot: std::sync::OnceLock::new(),
    }
}

/// Retain immutable spelling bytes and reserved slots while allowing subsequent independent mutation.
#[must_use = "keep the snapshot to read these IDs after the writable dictionary changes"]
pub fn share(dictionary: &Dictionary) -> FrozenDictionary {
    if dictionary.own.ends.is_empty() {
        return dictionary.prefix.clone();
    }
    dictionary
        .snapshot
        .get_or_init(|| snapshot(&dictionary.prefix, Arc::clone(&dictionary.own)))
        .clone()
}

/// Finalize the file. A live snapshot keeps its byte buffers at the same addresses.
#[must_use = "freezing consumes the dictionary, so keep the returned snapshot to read its IDs"]
pub fn freeze(dictionary: Dictionary) -> FrozenDictionary {
    dictionary
        .snapshot
        .into_inner()
        .unwrap_or_else(|| snapshot(&dictionary.prefix, dictionary.own))
}

/// A run's size class is its highest occupied size bit. Appending a suffix only merges
/// trailing runs in its class or smaller. Untouched prefix runs retain their existing indexes.
/// Every carried prefix slot advances at least one class, at most 32 times over the ID range.
/// An individual append can consolidate the entire prefix at a size-class boundary.
fn snapshot(prefix: &FrozenDictionary, own: Arc<SymbolSlots>) -> FrozenDictionary {
    if own.ends.is_empty() {
        return prefix.clone();
    }
    let mut runs = match prefix.0.as_ref() {
        SymbolSnapshot::Empty => return FrozenDictionary(Arc::new(SymbolSnapshot::Packed(own))),
        SymbolSnapshot::Packed(slots) => vec![SymbolRun {
            first: TextId(0),
            count: prefix.count(),
            index: RunIndex::Packed(Arc::clone(slots)),
        }],
        SymbolSnapshot::Runs { runs, .. } => runs.clone(),
    };
    let start = prefix.count();
    let suffix = SymbolRun {
        first: TextId(u32::try_from(start.0).unwrap_or_default()),
        count: TextCount(u64::try_from(own.ends.len()).unwrap_or(u64::MAX)),
        index: RunIndex::Packed(own),
    };
    let total = TextCount(start.0 + suffix.count.0);
    let mut length = suffix.count.0;
    let mut keep = runs.len();
    for run in runs.iter().rev() {
        if run.count.0.ilog2() > length.ilog2() {
            break;
        }
        length += run.count.0;
        keep -= 1;
    }
    if keep == runs.len() {
        runs.push(suffix);
    } else {
        let mut postings = RunPostings::default();
        let first = runs.get(keep).map_or(suffix.first, |run| run.first);
        for run in runs.drain(keep..).chain(std::iter::once(suffix)) {
            add_run(&mut postings, run);
        }
        runs.push(SymbolRun {
            first,
            count: TextCount(length),
            index: RunIndex::Merged(Arc::new(postings)),
        });
    }
    FrozenDictionary(Arc::new(SymbolSnapshot::Runs { runs, count: total }))
}

/// Consolidate one carried index. Previously indexed spellings retain their cached hash.
/// Only an original packed segment needs to hash its bytes on its first consolidation.
fn add_run(postings: &mut RunPostings, run: SymbolRun) {
    let start = postings.parts.len();
    let fingerprint = |address: &SymbolAddress| address.hash.0;
    match run.index {
        RunIndex::Packed(slots) => {
            for &slot in &slots.ordinary {
                let hash = hash(spelling(&slots, slot));
                let address = SymbolAddress {
                    part: SymbolPartNumber(start),
                    slot,
                    hash,
                };
                let _entry = postings
                    .ordinary
                    .insert_unique(hash.0, address, fingerprint);
            }
            postings.parts.push(SymbolPart {
                first: run.first,
                slots,
            });
        }
        RunIndex::Merged(index) => {
            postings.parts.extend_from_slice(&index.parts);
            for &address in &index.ordinary {
                let moved = SymbolAddress {
                    part: SymbolPartNumber(start + address.part.0),
                    ..address
                };
                let _entry = postings
                    .ordinary
                    .insert_unique(moved.hash.0, moved, fingerprint);
            }
        }
    }
}

/// Writes after a snapshot start a new packed suffix. Older snapshots retain the original buffers.
fn resume(dictionary: &mut Dictionary) {
    if let Some(snapshot) = dictionary.snapshot.take() {
        dictionary.prefix = snapshot;
        dictionary.own = Arc::default();
    }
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
        resume(self);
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
        resume(self);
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
