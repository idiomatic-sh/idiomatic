//! Pure language-fact data returned by a native syntax tree view.

use crate::{ByteSpan, FieldCode, Flag, KindBits};

/// Fixed 1,024-bit vocabulary kind membership set (matching the kernel vocabulary limit).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct KindMask {
    /// Sixteen 64-bit words covering kind codes `0..1024`.
    words: [u64; 16],
}

impl KindMask {
    /// Empty kind mask with no bits set.
    #[must_use]
    pub const fn empty() -> Self {
        Self { words: [0_u64; 16] }
    }

    /// Record `kind` in this mask.
    pub fn insert(&mut self, kind: KindBits) {
        let id = usize::from(u16::from(kind));
        debug_assert!(id < 1024, "KindMask supports kind codes 0..1024, got {id}");
        if let Some(word) = self.words.get_mut(id >> 6_u32) {
            *word |= 1_u64 << (id & 63);
        }
    }

    /// Whether `kind` is set in this mask.
    #[must_use]
    pub fn contains(&self, kind: KindBits) -> Flag {
        let id = usize::from(u16::from(kind));
        if self
            .words
            .get(id >> 6_u32)
            .is_some_and(|word| (word & (1_u64 << (id & 63))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether `self` and `other` share at least one set kind bit.
    #[must_use]
    pub fn intersects(&self, other: &Self) -> Flag {
        self.intersects_words(other, self.words.len())
    }

    /// Whether `self` and `other` share at least one set kind bit within the first `word_count` words.
    #[must_use]
    #[inline]
    pub fn intersects_words(&self, other: &Self, word_count: usize) -> Flag {
        let n = word_count.min(self.words.len());
        let mut i = 0;
        while i < n {
            if (self.words[i] & other.words[i]) != 0 {
                return Flag::Raised;
            }
            i += 1;
        }
        Flag::Lowered
    }

    /// Whether `self` contains zero bits outside `allowed`.
    #[must_use]
    pub fn is_subset_of(&self, allowed: &Self) -> Flag {
        if self
            .words
            .iter()
            .zip(&allowed.words)
            .all(|(&lhs, &rhs)| (lhs & !rhs) == 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Whether a production has direct sibling productions before and/or after it in its parent.
///
/// Pure language-neutral tree boundary fact (`Both` is the sound conservative default).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum SiblingEdges {
    /// May have both preceding and following sibling productions (or unknown).
    #[default]
    Both,
    /// First child in its parent's direct child list (cannot have a preceding sibling).
    NoPrev,
    /// Last child in its parent's direct child list (cannot have a following sibling).
    NoNext,
    /// Sole child in its parent's direct child list (neither preceding nor following sibling).
    Neither,
}

/// Direct cardinality-1 lookup result for a named child role.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum FieldChild<Node> {
    /// No direct child occupies this field.
    Absent,
    /// Exactly one direct child occupies this field.
    Single(Node),
    /// Multiple children (or a multi-child role) occupy this field; caller should read via `field_children`.
    Multiple,
}

/// Engine-owned traversal decision returned after visiting one AST production.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum WalkDecision {
    /// Descend into direct child productions in grammar order.
    Descend,
    /// Skip all descendants of this production.
    SkipSubtree,
}

/// Engine-owned pre-materialization interest for one AST production kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum NodeInterest {
    /// Neither this kind nor any of its descendants can match; skip the entire subtree immediately.
    SkipSubtree,
    /// This kind itself needs no callback, but descendants may; recurse directly into children.
    DescendOnly,
    /// Materialize `NodeFacts` and invoke `PreorderVisitor::enter` (and `leave` when descending).
    Visit,
}

/// Pure language-fact filter specifying which direct token kinds the caller requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum TokenSelection {
    /// Return every direct lexical token and trivia slice owned by the node.
    All,
    /// Return only direct tokens/trivia whose vocabulary kind is set in the mask.
    Only(KindMask),
}

/// Whether a parsed file may require control-flow graph construction during lazy analysis.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum FlowDemand {
    /// No active clause on this file reads control-flow properties.
    #[default]
    Dormant,
    /// At least one active clause on this file may request `flow_graph()` or `Flow*` facts.
    Active,
}

/// Direct operator token of a production resolved lazily in O(1) without scanning child tokens.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum NodeOperator {
    /// This production has no direct operator token.
    #[default]
    Absent,
    /// Direct operator token with its vocabulary kind, incoming grammar field, and source span.
    Present {
        /// Vocabulary kind of the operator token.
        kind: KindBits,
        /// Incoming grammar field code (for example `op` or `operator`).
        field: FieldCode,
        /// Half-open UTF-8 byte span of the operator in the file source.
        span: ByteSpan,
    },
}

/// Grammar-specific operator or modifier tag when present on a production.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum OperatorTag {
    /// This production carries no operator or modifier tag.
    #[default]
    Absent,
    /// Vocabulary kind of the operator or modifier token.
    Kind(KindBits),
}

/// Optional grammar kind identifying scoped suppression annotations (e.g., Rust `#[...]`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum AnnotationKind {
    /// This language carries no scoped AST suppression annotations.
    #[default]
    Absent,
    /// Vocabulary kind of scoped annotation productions.
    Kind(KindBits),
}

/// Structural identity and location of one grammar production.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct NodeFacts {
    /// Vocabulary kind of this production.
    pub kind: KindBits,
    /// Incoming grammar role from the parent, zero at the root.
    pub field: FieldCode,
    /// Operator or modifier tag when present.
    pub tag: OperatorTag,
    /// Half-open original byte range in the file source.
    pub span: ByteSpan,
}

/// Whether a lexical element is significant or trivia.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum TokenSignificance {
    /// Whitespace or comment.
    Trivia,
    /// Meaningful lexical token.
    Significant,
}

/// One direct lexical token or trivia slice exposed lazily on demand.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SyntaxToken {
    /// Vocabulary kind of this lexical element.
    pub kind: KindBits,
    /// Incoming grammar role from the enclosing production, zero when unfielded.
    pub field: FieldCode,
    /// Half-open original byte range in the file source.
    pub span: ByteSpan,
    /// Whether this element is significant or trivia.
    pub significance: TokenSignificance,
}
