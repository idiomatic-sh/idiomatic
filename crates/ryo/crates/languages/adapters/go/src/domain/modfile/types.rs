//! The types of the `modfile` concept: what it reads a line of a `go.mod` file into,
//! and `GoTreeWriter` bridging `Output` into `FileTreeWriter`.

use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, Output};
use ryo_language::{FieldCode, FileTreeWriter, NameText, Offset, TreeWrite as _};

/// What a piece of a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PieceKind {
    /// Spaces, tabs and line ends.
    Space,
    /// A word: a verb, a module path or a version, quoted or not.
    Word,
    /// The `(` that opens a block.
    Open,
    /// The `)` that closes a block.
    Close,
    /// A `//` comment, to the end of its line.
    Comment,
}

/// A piece of a line: its kind and the bytes of the file it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// What it is.
    pub kind: PieceKind,
    /// Where it starts in the file.
    pub start: Offset,
    /// Where it ends in the file.
    pub end: Offset,
}

/// Whether a block is open after a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Opened {
    /// No block is open.
    Closed,
    /// A block is open, from where it starts: its lines follow, up to its `)`.
    Open(Offset),
}

/// The walk's file tree writer, written through `Output`: every element with no field; the fields are given to the tree when it is
/// written, by `classify_written_fields`, which reads each element's role from the finished siblings.
pub(crate) struct GoTreeWriter<'b, 'w> {
    /// What it is written through.
    pub builder: &'b mut FileTreeWriter<'w>,
}

impl Output for GoTreeWriter<'_, '_> {
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.builder
            .enter_node(kind_bits(kind), FieldCode::from(0_u16), start);
    }

    fn token(&mut self, kind: Kind, start: Offset, end: Offset, _decoded: Option<NameText<'_>>) {
        self.builder
            .token(kind_bits(kind), FieldCode::from(0_u16), start, end);
    }

    fn leave(&mut self, end: Offset) {
        self.builder.leave_node(end);
    }

    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
    }
}
