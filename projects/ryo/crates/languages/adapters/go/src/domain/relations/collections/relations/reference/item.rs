//! The `reference` relation of the language: a name used where it is not declared, and a dotted name used, by the whole dotted text:
//! `a.b.c` is one reference, not also `a`. The names a declaration writes are no reference, and neither is the name after a dot or a
//! label. The key of a composite literal is a field or a variable, which the language cannot tell apart without types: its target is the
//! unknown value of an ambiguous key.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::slots::interface::SlotsServicePort;
use ryo_language::Reference;
/// The reader the `parse` contract hands the `reference` relation to, which reads its rows from a file's tree.
pub(super) struct ReferenceItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> ReferenceItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    ReferenceItem<I,R:SlotsServicePort> => Reference, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            let words = WalkWords::from((words,&mut *file.scratch));
            for row in owner.reader.reference_rows(&file.tree, &words) { rows.write(row); }
    }
}
