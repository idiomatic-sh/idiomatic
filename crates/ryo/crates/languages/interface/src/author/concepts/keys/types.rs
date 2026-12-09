//! Data types for retained structural key interning and expression-shape words.

use rustc_hash::FxHashMap;
use ryo_relations::Symbol;
use ryo_table::Position;
use ryo_tree::{FieldCode, KindBits, PropertyId};

/// Outcome of pushing one word into a `RetainedKeyIndex`'s scratch key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyWordPush {
    /// Word was appended to the active key buffer.
    Pushed,
    /// Allocation failed and the index has been marked partial.
    IndexPartial,
}

/// Tagged word inside an expression's structural key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShapeWord {
    /// Parsed grammar node kind.
    Kind(KindBits),
    /// Direct child role and its resolved equivalence class.
    Child {
        /// Grammar field filled by the child.
        field: FieldCode,
        /// Representative position of the child's shape class.
        child: Position,
    },
    /// Significant operator or keyword token with its spelling.
    Token {
        /// Grammar token kind.
        kind: KindBits,
        /// Interned token spelling.
        text: Symbol,
    },
    /// Canonical identifier spelling.
    Identifier(Symbol),
    /// Decoded literal value spelling.
    Literal(Symbol),
    /// Scalar parser property captured on the node.
    Property {
        /// Property vocabulary code.
        property: PropertyId,
        /// Interned property text.
        text: Symbol,
    },
}

/// Reusable per-file index of complete structural keys, keeping capacity between files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedKeyIndex<Class, Word>(RetainedKeyStorage<Class, Word>);

impl<Class, Word> Default for RetainedKeyIndex<Class, Word> {
    fn default() -> Self {
        Self(RetainedKeyStorage::default())
    }
}

impl<Class, Word> RetainedKeyIndex<Class, Word> {
    /// Borrows the internal storage for read access inside the crate.
    #[inline]
    pub(crate) const fn storage(&self) -> &RetainedKeyStorage<Class, Word> {
        &self.0
    }

    /// Borrows the internal storage mutably inside the crate.
    #[inline]
    pub(crate) const fn storage_mut(&mut self) -> &mut RetainedKeyStorage<Class, Word> {
        &mut self.0
    }
}

/// Index into `RetainedKeyStorage::records`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyRecordIndex(pub usize);

/// Index into `RetainedKeyStorage::words`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyWordIndex(pub usize);

/// Half-open range of words in `RetainedKeyStorage::words` for one interned key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WordRange {
    /// First word index.
    pub start: KeyWordIndex,
    /// Exclusive ending word index.
    pub end: KeyWordIndex,
}

/// Intrusive collision chain link inside a digest bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyBucketLink {
    /// Earlier record sharing the same digest.
    Previous(KeyRecordIndex),
    /// First record placed into this bucket.
    First,
}

/// Stored full key, representative occurrence, and bucket collision link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyRecord {
    /// Complete word slice in the arena.
    pub words: WordRange,
    /// First occurrence with this structural key.
    pub representative: Position,
    /// Previous record in the same hash bucket.
    pub previous: KeyBucketLink,
}

/// Non-cryptographic hash choosing a candidate bucket (never decides equality alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct KeyDigest(pub u64);

/// Lifecycle state of a `RetainedKeyIndex` for the current file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KeyState {
    /// Freshly cleared; keys have not been built for this file yet.
    #[default]
    Fresh,
    /// Complete index covering every eligible occurrence.
    Complete,
    /// Syntax diagnostics prevented building shape classes.
    IncompleteSyntax,
    /// Some key could not be built or storage could not grow.
    Partial,
}

/// Internal buffers backing `RetainedKeyIndex`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RetainedKeyStorage<Class, Word> {
    /// Equivalence class per element position, when assigned.
    pub classes: Vec<Option<Class>>,
    /// Arena storing each distinct key's words once.
    pub words: Vec<Word>,
    /// Records with representatives and bucket links.
    pub records: Vec<KeyRecord>,
    /// Bucket heads keyed by digest.
    pub buckets: FxHashMap<KeyDigest, KeyRecordIndex>,
    /// Scratch buffer for the key currently being assembled.
    pub scratch: Vec<Word>,
    /// Completion state for the current file.
    pub state: KeyState,
}

impl<Class, Word> Default for RetainedKeyStorage<Class, Word> {
    fn default() -> Self {
        Self {
            classes: Vec::new(),
            words: Vec::new(),
            records: Vec::new(),
            buckets: FxHashMap::default(),
            scratch: Vec::new(),
            state: KeyState::default(),
        }
    }
}
