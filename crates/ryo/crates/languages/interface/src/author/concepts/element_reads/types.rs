//! Element table storage, builder state, tree view, and direct-child iterator.

use crate::author::concepts::diagnostics::types::Diagnostics;
use crate::author::concepts::flow::types::FlowGraph;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{ByteSlice, Bytes};
use ryo_relations::{FileId, Symbol};
use ryo_table::{Count, Offset, Position};
use ryo_tree::{
    ChildOrdinal, EmbeddedSource, Expanded, Extent, FieldCode, Flags, KindBits, PropertyId,
    SyntaxAcceptance,
};

/// Whether a `Children` cursor still has candidate positions to inspect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChildCursorState {
    /// Cursor may still yield positions up to `last`.
    Active,
    /// Cursor has finished (or wrapped at `u32::MAX`) and yields `None`.
    Exhausted,
}

/// Direct children of one parent element in order, skipping each child's subtree.
#[derive(Clone, Debug)]
pub struct Children<'a> {
    /// Element table being traversed.
    elements: &'a Elements,
    /// Next candidate child position.
    next: Position,
    /// Inclusive last position inside the parent's subtree.
    last: Position,
    /// Whether iteration has already terminated (prevents `u32::MAX` wraparound).
    state: ChildCursorState,
}

impl<'a> Children<'a> {
    /// Constructs a direct-child iterator over `[next, last]` in `elements`.
    #[inline]
    pub(crate) const fn new(
        elements: &'a Elements,
        next: Position,
        last: Position,
        state: ChildCursorState,
    ) -> Self {
        Self {
            elements,
            next,
            last,
            state,
        }
    }
}

impl Iterator for Children<'_> {
    type Item = Position;

    fn next(&mut self) -> Option<Position> {
        if self.state == ChildCursorState::Exhausted || self.next > self.last {
            self.state = ChildCursorState::Exhausted;
            return None;
        }
        let child = self.next;
        let Ok(slot) = usize::try_from(u32::from(child)) else {
            return None;
        };
        let size = *self.elements.inner().size.values.get(slot)?;
        let step = u32::from(size).checked_add(1_u32);
        match step.and_then(|delta| u32::from(child).checked_add(delta)) {
            Some(following) => self.next = Position::from(following),
            None => self.state = ChildCursorState::Exhausted,
        }
        Some(child)
    }
}

/// Result of reading the first direct token child's text under a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstToken {
    /// Found a direct token child with this interned spelling.
    Text(Symbol),
    /// The node had no direct token child.
    NoToken,
}

/// Columnar preorder element table for one file, cleared and reused across files.
#[derive(Debug, Default)]
pub struct Elements(ElementsInner);

impl Elements {
    /// Borrows the internal columns and engine state for crate reads.
    #[inline]
    pub(crate) const fn inner(&self) -> &ElementsInner {
        &self.0
    }

    /// Borrows the internal columns and engine state mutably for crate writes.
    #[inline]
    pub(crate) const fn inner_mut(&mut self) -> &mut ElementsInner {
        &mut self.0
    }
}

/// Write-only handle through which a syntax walk populates one file's `Elements` and `Symbols`.
#[derive(Debug)]
pub struct TableBuilder<'a>(BuilderEngine<'a>);

impl<'a> TableBuilder<'a> {
    /// Wraps a `BuilderEngine` inside an opaque `TableBuilder`.
    #[inline]
    pub(crate) const fn from_engine(engine: BuilderEngine<'a>) -> Self {
        Self(engine)
    }

    /// Borrows the underlying `BuilderEngine` mutably inside the crate.
    #[inline]
    pub(crate) const fn engine_mut(&mut self) -> &mut BuilderEngine<'a> {
        &mut self.0
    }
}

/// Read-only view of one file's element table paired with its source bytes and file identifier.
#[derive(Clone, Copy, Debug)]
pub struct Tree<'a> {
    /// Preorder syntax element table.
    pub elements: &'a Elements,
    /// Borrowed source bytes of the file.
    pub source: ByteSlice<'a>,
    /// File identifier assigned by the run.
    pub file: FileId,
}

/// One typed column storing native elements followed by adopted expansion elements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Numbers<T> {
    /// All stored values (native tree followed by adopted elements).
    pub values: Vec<T>,
    /// Number of trailing adopted elements excluded from the file's own tree.
    pub added: Count,
}

impl<T> Default for Numbers<T> {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            added: Count::from(0_usize),
        }
    }
}

impl<T> Numbers<T> {
    /// Number of elements belonging to the file's own tree (excluding trailing adopted rows).
    #[inline]
    pub(crate) fn own_len(&self) -> Count {
        Count::from(self.values.len().saturating_sub(usize::from(self.added)))
    }
}

/// Internal columns and auxiliary state of an `Elements` table.
#[derive(Debug, Default)]
pub(crate) struct ElementsInner {
    /// Language kind code per element.
    pub kind: Numbers<KindBits>,
    /// Structural bit flags per element (`TOKEN`, `IMPLIED`).
    pub flags: Numbers<Flags>,
    /// Starting source byte offset per element.
    pub start: Numbers<Offset>,
    /// Exclusive ending source byte offset per element.
    pub end: Numbers<Offset>,
    /// Number of descendants below each element.
    pub size: Numbers<Extent>,
    /// Parent position per element (roots are self-parented).
    pub parent: Numbers<Position>,
    /// Zero-based sibling ordinal per element.
    pub ordinal: Numbers<ChildOrdinal>,
    /// Field role code per element (`NO_FIELD` when unset).
    pub field: Numbers<FieldCode>,
    /// Interned spelling symbol per element (`NO_SYMBOL` for plain nodes).
    pub text: Numbers<Symbol>,
    /// Auxiliary table state (open stack, decoded text, expansions, diagnostics, flow).
    pub engine: ElementsEngine,
}

/// One currently open parent node on the builder stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenElement {
    /// Position of the open node.
    pub position: Position,
    /// Sibling ordinal for the next child pushed under `position`.
    pub next: ChildOrdinal,
}

/// Whether preorder element start offsets stayed monotonically non-decreasing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SourceOrder {
    /// Source starts never decreased.
    #[default]
    Forward,
    /// An unlocated or reordered node broke monotonic source starts.
    Reordered,
}

/// Order-independent checksum over a file's named kind vocabulary.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct KindSum(pub u64);

/// Opaque per-file parser scratch kept for optional downstream consumers.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct LanguageScratch(pub Option<Box<dyn std::any::Any + Send>>);

#[cfg(test)]
impl std::fmt::Debug for LanguageScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Scratch")
    }
}

/// Scalar property or decoded token value recorded for one element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodedProperty {
    /// Owning element position.
    pub element: Position,
    /// Property code (`0` for the element's primary decoded value).
    pub property: PropertyId,
    /// Starting byte offset into `ElementsEngine::decoded_text`.
    pub from: Offset,
    /// Exclusive ending byte offset into `ElementsEngine::decoded_text`.
    pub to: Offset,
}

/// Composite lookup key for binary search over `DecodedProperty` slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ElementPropertyKey {
    /// Owning element position.
    pub element: Position,
    /// Scalar property identifier.
    pub property: PropertyId,
}

/// Auxiliary state stored beside the columns of `Elements`.
#[derive(Debug, Default)]
pub(crate) struct ElementsEngine {
    /// Parser acceptance verdict for the current file.
    pub syntax_acceptance: SyntaxAcceptance,
    /// Whether native preorder preserved non-decreasing source starts.
    pub source_order: SourceOrder,
    /// Kind vocabulary names indexed by kind number (used in completion tests).
    #[cfg(test)]
    pub names: Vec<Symbol>,
    /// Vocabulary checksum (used in completion tests).
    #[cfg(test)]
    pub vocabulary: KindSum,
    /// Prefix sums indexing `kind_order` by kind code.
    #[cfg(test)]
    pub kind_start: Vec<Count>,
    /// Element positions grouped by kind code.
    #[cfg(test)]
    pub kind_order: Vec<Position>,
    /// Field vocabulary names indexed by field code.
    #[cfg(test)]
    pub field_names: Vec<Symbol>,
    /// Sorted list of decoded token texts and node properties.
    pub decoded: Vec<DecodedProperty>,
    /// Shared byte arena for decoded token texts and node properties.
    pub decoded_text: Bytes,
    /// Recorded macro expansion marks in position order.
    pub expanded: Vec<Expanded>,
    /// Embedded syntax regions appended outside the native tree.
    pub embedded: Vec<EmbeddedSource>,
    /// Active open-node stack during tree construction.
    pub open: Vec<OpenElement>,
    /// Retained parser scratch (test-only).
    #[cfg(test)]
    pub retained: LanguageScratch,
    /// Control-flow graphs retained with the element table.
    pub flow: FlowGraph,
    /// Auxiliary language-private note bytes.
    pub notes: Bytes,
    /// Parser diagnostics recorded for the current file.
    pub diagnostics: Diagnostics,
    /// Starting position of adopted expansion rows, if any.
    pub expanded_from: Option<Position>,
}

/// Whether a `TableBuilder` writes into its backing table or discards all events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableWriting {
    /// Persist every element, symbol, property, and diagnostic.
    Writes,
    /// Discard writes (used to measure parser-only cost in tests).
    #[cfg(test)]
    Discards,
}

/// Whether decoded token texts are retained while building an element table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodedRetention {
    /// Record decoded token spellings in `decoded` and `decoded_text`.
    Keep,
    /// Skip recording decoded token spellings.
    #[cfg(test)]
    Skip,
}

/// Internal state held by `TableBuilder`.
#[derive(Debug)]
pub(crate) struct BuilderEngine<'a> {
    /// Whether decoded token texts are retained.
    pub keep_decoded: DecodedRetention,
    /// Backing element table.
    pub elements: &'a mut Elements,
    /// Backing symbol table.
    pub symbols: &'a mut Symbols,
    /// Borrowed physical source bytes.
    pub source: ByteSlice<'a>,
    /// Borrowed logical source bytes while writing an embedded expression.
    pub logical_source: Option<ByteSlice<'a>>,
    /// Write or discard mode.
    pub writing: TableWriting,
}

/// Completion handle for finishing an element table in private completion tests.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct ElementCompletion<'a>(CompletionEngine<'a>);

#[cfg(test)]
impl<'a> ElementCompletion<'a> {
    /// Wraps a `CompletionEngine` inside an `ElementCompletion`.
    #[inline]
    pub(crate) const fn from_engine(engine: CompletionEngine<'a>) -> Self {
        Self(engine)
    }

    /// Borrows the underlying `CompletionEngine` mutably.
    #[inline]
    pub(crate) const fn engine_mut(&mut self) -> &mut CompletionEngine<'a> {
        &mut self.0
    }
}

/// Internal state held by `ElementCompletion`.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct CompletionEngine<'a> {
    /// Element table being completed.
    pub elements: &'a mut Elements,
    /// Symbol table for kind/field vocabulary names.
    pub symbols: &'a mut Symbols,
    /// Borrowed source bytes.
    pub source: ByteSlice<'a>,
    /// File identifier.
    pub file: FileId,
}
