//! The `reference` relation of the language: a name used where it is not declared, and a dotted name used, by the whole dotted text:
//! `a.b.c` is one reference, not also `a`. The names a declaration writes are no reference, and neither is the name after a dot or a
//! label. The key of a composite literal is a field or a variable, which the language cannot tell apart without types: its target is the
//! unknown value of an ambiguous key.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::slots::interface::Slots;
use ryo_language::FillItem;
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

impl<I: ryo_language::Instruments, R: Slots + Send + Sync + 'static> FillItem
    for ReferenceItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Reference;
    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::ReferenceRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.reference_rows(&file.tree, &words, rows);
        }
    }
}
