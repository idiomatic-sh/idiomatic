//! What the `syntax` port asks of the outside: Python text in, the file tree of its syntax tree out.

use super::types::{PythonSourceKind, ReportedSyntax, SyntaxSource};
use crate::domain::node::types::Walked;
use ryo_language::{FileTreeWriter, Position};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Reads Python text into `builder`, invokes `on_walked` for string-annotation expansion rounds,
    /// and finally lends the completed `WalkedTree` while parses remain live.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        source_kind: PythonSourceKind,
        reported: ReportedSyntax,
        builder: &mut FileTreeWriter<'_>,
        names: crate::domain::model_lexical::types::WalkNames,
        on_walked: &mut impl FnMut(Walked<'_, '_, '_>) -> Vec<Position>,
    );
}
