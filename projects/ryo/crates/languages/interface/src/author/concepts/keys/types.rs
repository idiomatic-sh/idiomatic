//! Data types for retained structural key interning and expression-shape words.

use rustc_hash::FxHashMap;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::{FieldCode, KindBits, PropertyId};

/// Result of attempting to intern a complete structural key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternedKey {
    /// First position with the same complete word sequence.
    Representative(Position),
    /// Storage failed and no classes from this file may be published.
    Refused,
}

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
pub struct RetainedKeyIndex<Class, Word> {
    /// Equivalence class per element position, when assigned.
    pub(crate) classes: Vec<Option<Class>>,
    /// Arena storing each distinct key's words once.
    pub(crate) words: Vec<Word>,
    /// Records with representatives and bucket links.
    pub(crate) records: Vec<KeyRecord>,
    /// Bucket heads keyed by digest.
    pub(crate) buckets: FxHashMap<KeyDigest, KeyRecordIndex>,
    /// Scratch buffer for the key currently being assembled.
    pub(crate) scratch: Vec<Word>,
    /// Completion state for the current file.
    pub(crate) state: KeyState,
}

/// Index into `RetainedKeyIndex::records`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyRecordIndex(pub usize);

/// Index into `RetainedKeyIndex::words`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyWordIndex(pub usize);

/// Half-open range of words in `RetainedKeyIndex::words` for one interned key.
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
    /// A pass has started and has not yet committed every classification.
    Building,
    /// Complete index covering every eligible occurrence.
    Complete,
    /// Syntax diagnostics prevented building shape classes.
    IncompleteSyntax,
    /// Some key could not be built or storage could not grow.
    Partial,
}

/// How to classify the key a provider just described.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStep {
    /// Intern the accumulated words.
    Built,
    /// Leave this position without a class.
    Skipped,
    /// The provider could not produce a complete key.
    Refused,
}

/// Whether the caller can publish the complete set of classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyBatch {
    /// Each requested position was either assigned or explicitly skipped.
    Complete,
    /// No classes may be published from this pass.
    Partial,
}

/// Position-indexed result of a complete reverse pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructuralKeySlot {
    /// The provider explicitly skipped this position.
    Skipped,
    /// Representative of an interned key.
    Class(Position),
}

/// Reusable per-file buffer holding position-indexed structural key classifications.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StructuralKeySlots(pub Vec<StructuralKeySlot>);

impl core::ops::Deref for StructuralKeySlots {
    type Target = Vec<StructuralKeySlot>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for StructuralKeySlots {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[StructuralKeySlot]> for StructuralKeySlots {
    fn as_ref(&self) -> &[StructuralKeySlot] {
        &self.0
    }
}

impl From<Vec<StructuralKeySlot>> for StructuralKeySlots {
    fn from(value: Vec<StructuralKeySlot>) -> Self {
        Self(value)
    }
}

impl<const N: usize> PartialEq<[StructuralKeySlot; N]> for StructuralKeySlots {
    fn eq(&self, other: &[StructuralKeySlot; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}
