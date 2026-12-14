//! The `defines` relation of the language: every name a file declares or brings in: functions and methods, types, constants and
//! variables, imported names, fields and methods of types, parameters, results and receivers, type parameters, and the names a short
//! variable declaration or a `range` clause declares, each in the function that holds it. The blank identifier declares nothing. An
//! import of `.` brings in names it cannot list: its name is the unknown value of a dot import.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::interface::FillItem;
use ryo_language::Defines;

/// The reader the `parse` contract hands the `defines` relation to, which reads its rows from a file's tree.
pub(super) struct DefinesItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> DefinesItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: Definitions + Send + Sync + 'static> FillItem<I>
    for DefinesItem<I, R>
{
    type Relation = Defines;
    ryo_language::fills! {
        method DefinesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut crate::domain::file_view::types::GoFile<'_, I>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::DefinesRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.defines_rows(&file.tree, &words, rows);
        }
    }
}
