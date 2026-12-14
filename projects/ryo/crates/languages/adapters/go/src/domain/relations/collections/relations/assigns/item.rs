//! The `assigns` relation of the language: the string whose value is known that `=`, `:=`, `var` or `const` binds to a name, linked to
//! the name and the string, owned by the function it is in or the file's start. Each name is paired with the value at its place.

use crate::domain::definitions::interface::Definitions;
use ryo_language::Assigns;
use ryo_language::FillItem;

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

impl<I: ryo_language::Instruments, R: Definitions + Send + Sync + 'static> FillItem
    for AssignsItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Assigns;
    ryo_language::fills! {
        method AssignsItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::AssignsRow>,
        ) {
            self.reader.assigns_rows(&file.tree, rows);
        }
    }
}
