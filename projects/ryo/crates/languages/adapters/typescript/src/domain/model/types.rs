//! The types of the `model` concept: plain data, public fields and derives, with no constructor and no inherent impl. What the
//! language's readers work out of a file once, on the first read that asks.
use core::ops::{Deref, DerefMut};
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::author::concepts::keys::types::RetainedKeyIndex;
use ryo_language::author::concepts::keys::types::ShapeWord;
use ryo_language::author::concepts::keys::types::StructuralKeySlots;
use std::cell::RefCell;

/// One name a declaration of the file binds, by where its binding identifier starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BoundName {
    /// Where the binding identifier starts.
    pub start: Offset,
    /// The declaration that binds the name: the id of its `defines` row.
    pub at: Position,
    /// Where the name it declares again was first declared, when the semantic pass says it declares a name again.
    pub redeclares: Option<Offset>,
}

/// Whether a file's names are worked out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum IndexState {
    /// Not yet, for this file.
    #[default]
    Pending,
    /// They are.
    Indexed,
}

/// The names a file's declarations bind, worked out on a reader's first lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BindingIndex {
    /// Whether the names are worked out for the file.
    pub state: IndexState,
    /// The names, by where the name each declares was first declared, then by their own start: the declarations of one name are
    /// together, its first declaration first.
    pub names: Vec<BoundName>,
}

/// Reusable text assembly buffer for `WordSink`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WordBuffer(pub String);

/// Retained shape-key index and per-position equivalence class table reused across files.
#[derive(Debug, Default)]
pub(crate) struct ShapeTable {
    /// Engine-owned structural key arena and hash buckets.
    pub index: RetainedKeyIndex<Position, ShapeWord>,
    /// Assigned equivalence class for each position in the current file.
    pub classes: StructuralKeySlots,
}

/// Reusable line-start offset buffer for `source_location` fills.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineStarts(pub Vec<Offset>);

impl Deref for LineStarts {
    type Target = Vec<Offset>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for LineStarts {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[Offset]> for LineStarts {
    fn as_ref(&self) -> &[Offset] {
        &self.0
    }
}

impl From<Vec<Offset>> for LineStarts {
    fn from(value: Vec<Offset>) -> Self {
        Self(value)
    }
}

/// The indexes the readers of a file build on demand; each is emptied for the next file and keeps its capacity.
#[derive(Debug, Default)]
pub(crate) struct ReadIndexes {
    /// The names the file's declarations bind, by where each name is first declared.
    pub bindings: RefCell<BindingIndex>,
    /// Retained shape-key table reused across files for `expression_shape`.
    pub shapes: RefCell<ShapeTable>,
    /// Reusable line-start offset buffer for `source_location`.
    pub lines: RefCell<LineStarts>,
    /// Reusable text assembly buffer for `WordSink`.
    pub word_buf: RefCell<WordBuffer>,
}
