//! Data types for retained structural key interning and expression-shape words.

use hashbrown::HashTable;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::{FieldCode, KindBits, PropertyId};
use std::hash::{Hash, Hasher};

/// Result of attempting to intern a complete structural key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternedKey {
    /// First position with the same complete word sequence.
    Representative(Position),
    /// Storage failed and no classes from this file may be published.
    Refused,
}

/// Outcome of interning one local key-text spelling into a `RetainedKeyIndex`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyTextSymbol {
    /// Local symbol uniquely identifying the text within the current pass.
    Interned(Symbol),
    /// Allocation or capacity limit failed and the index has been marked partial.
    IndexPartial,
}

/// Metadata for one pooled non-inline key-text spelling in `KeyTextPool::bytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyTextEntry {
    /// Cached hash for fast H2-collision rejection and zero-rehash table growth.
    pub digest: KeyDigest,
    /// First byte offset in `KeyTextPool::bytes`.
    pub start: KeyWordIndex,
    /// Exclusive ending byte offset in `KeyTextPool::bytes`.
    pub end: KeyWordIndex,
}

/// Reusable per-file local string interner for structural key words that do not escape the pass.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyTextPool {
    /// Concatenated UTF-8 bytes of all distinct pooled strings (length >= 4).
    pub bytes: Vec<u8>,
    /// Metadata for each distinct pooled string; its slot index is its local `Symbol` value.
    pub entries: Vec<KeyTextEntry>,
    /// Open-addressed lookup table mapping string digests to entry indices.
    pub table: HashTable<KeyRecordIndex>,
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
#[derive(Clone, Copy, Debug, Eq)]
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

impl From<ShapeWord> for u64 {
    #[inline]
    fn from(word: ShapeWord) -> Self {
        match word {
            ShapeWord::Kind(kind) => Self::from(u16::from(kind)),
            ShapeWord::Child { field, child } => {
                (1_u64 << 48_u32)
                    | (Self::from(u16::from(field)) << 32_u32)
                    | Self::from(u32::from(child))
            }
            ShapeWord::Token { kind, text } => {
                (2_u64 << 48_u32)
                    | (Self::from(u16::from(kind)) << 32_u32)
                    | Self::from(u32::from(text))
            }
            ShapeWord::Identifier(symbol) => (3_u64 << 48_u32) | Self::from(u32::from(symbol)),
            ShapeWord::Literal(symbol) => (4_u64 << 48_u32) | Self::from(u32::from(symbol)),
            ShapeWord::Property { property, text } => {
                (5_u64 << 48_u32)
                    | (Self::from(u16::from(property)) << 32_u32)
                    | Self::from(u32::from(text))
            }
        }
    }
}

impl PartialEq for ShapeWord {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        u64::from(*self) == u64::from(*other)
    }
}

impl Hash for ShapeWord {
    #[inline]
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        state.write_u64(u64::from(*self));
    }

    #[inline]
    fn hash_slice<H>(data: &[Self], state: &mut H)
    where
        H: Hasher,
    {
        state.write_usize(data.len());
        for word in data {
            state.write_u64(u64::from(*word));
        }
    }
}

/// Reusable per-file index of complete structural keys, keeping capacity between files.
#[derive(Clone, Debug)]
pub struct RetainedKeyIndex<Class, Word> {
    /// Equivalence class per element position, when assigned.
    pub(crate) classes: Vec<Option<Class>>,
    /// Arena storing each distinct key's words once.
    pub(crate) words: Vec<Word>,
    /// Records with representatives and word-arena ranges.
    pub(crate) records: Vec<KeyRecord>,
    /// Flat open-addressed hash table mapping key digests to record indices.
    pub(crate) buckets: HashTable<KeyRecordIndex>,
    /// Reusable local text interner for structural key spellings scoped to one pass.
    pub(crate) texts: KeyTextPool,
    /// Scratch buffer for the key currently being assembled.
    pub(crate) scratch: Vec<Word>,
    /// Completion state for the current file.
    pub(crate) state: KeyState,
}

impl<Class, Word> PartialEq for RetainedKeyIndex<Class, Word>
where
    Class: PartialEq,
    Word: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state
            && self.classes == other.classes
            && self.words == other.words
            && self.records == other.records
            && self.scratch == other.scratch
            && self.buckets.len() == other.buckets.len()
            && self.texts.bytes == other.texts.bytes
            && self.texts.entries == other.texts.entries
            && self.texts.table.len() == other.texts.table.len()
    }
}

impl<Class, Word> Eq for RetainedKeyIndex<Class, Word>
where
    Class: Eq,
    Word: Eq,
{
}

/// Index into `RetainedKeyIndex::records`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyRecordIndex(pub u32);

/// Index into `RetainedKeyIndex::words`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyWordIndex(pub u32);

/// Half-open range of words in `RetainedKeyIndex::words` for one interned key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WordRange {
    /// First word index.
    pub start: KeyWordIndex,
    /// Exclusive ending word index.
    pub end: KeyWordIndex,
}

/// Stored full key digest, word range, and representative occurrence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyRecord {
    /// Cached digest for fast H2-collision rejection and zero-rehash table growth.
    pub digest: KeyDigest,
    /// Complete word slice in the arena.
    pub words: WordRange,
    /// First occurrence with this structural key.
    pub representative: Position,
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
