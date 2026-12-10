//! What the `syntax` port asks of the outside: Python text in, the file tree of its syntax tree out.

use super::types::{PythonSourceKind, ReportedSyntax, SyntaxSource};
use crate::domain::node::types::{WalkBuffers, Walked};
use ryo_language::{FileTreeWriter, Position};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Reads Python text into `builder`, invokes `on_walked` for string-annotation expansion rounds,
    /// and finally lends the completed `WalkedTree` while parses remain live, returning `buffers`
    /// with retained capacities for reuse on the next file.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        source_kind: PythonSourceKind,
        reported: ReportedSyntax,
        builder: &mut FileTreeWriter<'_>,
        buffers: WalkBuffers,
        on_walked: &mut impl FnMut(Walked<'_, '_, '_>, &mut Vec<Position>),
    ) -> WalkBuffers;
}
