//! The `directive` relation of the language: every build constraint line of a file's header, `//go:build` and `// +build`, by its kind
//! and its expression, as `go/build` reads them.

use crate::domain::constraints::interface::ConstraintsServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use ryo_language::Directive;
/// The reader the `parse` contract hands the `directive` relation to, which reads its rows from a file's tree.
pub(super) struct DirectiveItem<I, C> {
    /// Worker recorder.
    instruments: I,
    /// Header reader selected by the worker.
    constraints: C,
}
impl<I, C> DirectiveItem<I, C> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, constraints: C) -> Self {
        Self {
            instruments,
            constraints,
        }
    }
}

ryo_language::fills! {
    DirectiveItem<I,C:ConstraintsServicePort> => Directive, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.constraints.directive_rows(&file.tree, &words) { rows.write(row); }
    }
}
