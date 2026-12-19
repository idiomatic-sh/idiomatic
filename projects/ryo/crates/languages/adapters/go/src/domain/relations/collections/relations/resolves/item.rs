//! The `resolves` relation of the language: each identifier written as a type, with the `type` declaration of the file or the block
//! that binds it where it is written. A name qualified by a package (`pkg.Type`) and a type of another file of the package are not
//! resolved.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::specs::interface::SpecsServicePort;
use ryo_language::Resolves;
/// The reader the `parse` contract hands the `resolves` relation to, which reads its rows from a file's tree.
pub(super) struct ResolvesItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> ResolvesItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    ResolvesItem<I,R:SpecsServicePort> => Resolves, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.resolves_rows(&file.tree, &words) { rows.write(row); }
    }
}
