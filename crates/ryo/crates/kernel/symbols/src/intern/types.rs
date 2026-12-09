//! Mutable dictionary storage.

use crate::lookup::types::{FrozenDictionary, SymbolSlots};

/// Worker-owned additions over an immutable base.
///
/// ```
/// use ryo_symbols::{FrozenDictionary, Intern, Lookup, TextBytes, TextLookup};
/// use ryo_symbols::intern::service::{freeze, layer};
///
/// let mut words = layer(&FrozenDictionary::default());
/// let name = TextBytes::from(&b"name"[..]);
/// let id = words.intern(name);
/// let base = freeze(words);
/// assert_eq!(base.find(name), TextLookup::Found(id));
/// assert_eq!(base.text(id), name);
/// ```
#[derive(Debug)]
pub struct Dictionary(DictionaryState);

/// Internal storage of a worker dictionary layer.
#[derive(Debug)]
pub(crate) struct DictionaryState {
    /// File origin retained by clear.
    pub base: FrozenDictionary,
    /// A read-only layer allocates its private suffix on its first write.
    pub own: Option<std::sync::Arc<SymbolSlots>>,
    /// Read prefix until clear (includes worker seeds that the public base excludes).
    pub prefix: ReadPrefix,
    /// Exclusive end of all addressable IDs, including reserved slots.
    pub next: crate::lookup::types::TextCount,
}

impl From<DictionaryState> for Dictionary {
    fn from(state: DictionaryState) -> Self {
        Self(state)
    }
}

impl AsRef<DictionaryState> for Dictionary {
    fn as_ref(&self) -> &DictionaryState {
        &self.0
    }
}

impl AsMut<DictionaryState> for Dictionary {
    fn as_mut(&mut self) -> &mut DictionaryState {
        &mut self.0
    }
}

/// Readable shared spelling prefix for a worker.
#[derive(Debug)]
pub(crate) enum ReadPrefix {
    /// The original file table already holds the readable prefix.
    Base,
    /// A worker seed or previously published worker suffix.
    Frozen(FrozenDictionary),
}

/// Which public operation reports a full dictionary.
#[derive(Clone, Copy)]
pub(super) enum SlotOperation {
    /// Ordinary interning.
    Intern,
    /// An unindexed reservation.
    Reserve,
}
