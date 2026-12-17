//! The `assigns` relation of the language: the string whose value is known that `=`, `:=`, `var` or `const` binds to a name, linked to
//! the name and the string, owned by the function it is in or the file's start. Each name is paired with the value at its place.

use crate::domain::definitions::interface::DefinitionsServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::Assigns;
/// The reader the `parse` contract hands the `assigns` relation to, which reads its rows from a file's tree.
pub(super) struct AssignsItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> AssignsItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    AssignsItem<I,R:DefinitionsServicePort> => Assigns, file<'f>(GoFile<'f>) |file, _words, rows, _kit, owner| {
            for row in owner.reader.assigns_rows(&file.tree) { rows.write(row); }
    }
}
