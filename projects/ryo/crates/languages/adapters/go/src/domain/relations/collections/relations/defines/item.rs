//! The `defines` relation of the language: every name a file declares or brings in: functions and methods, types, constants and
//! variables, imported names, fields and methods of types, parameters, results and receivers, type parameters, and the names a short
//! variable declaration or a `range` clause declares, each in the function that holds it. The blank identifier declares nothing. An
//! import of `.` brings in names it cannot list: its name is the unknown value of a dot import.

use crate::domain::file_view::interface::FileViewServicePort;

use crate::domain::definitions::interface::Definitions;
use ryo_language::Defines;
use ryo_language::FillItem;

/// The reader the `parse` contract hands the `defines` relation to, which reads its rows from a file's tree.
pub(super) struct DefinesItem<I, V, R> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Bound domain reader.
    reader: R,
}
impl<I, V, R> DefinesItem<I, V, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, views: V, reader: R) -> Self {
        Self {
            instruments,
            views,
            reader,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    R: Definitions + Send + Sync + 'static,
> FillItem for DefinesItem<I, V, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Defines;
    ryo_language::fills! {
        method DefinesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::DefinesRow>,
        ) {
            let words = self.views.words(words, file.scratch);
            self.reader.defines_rows(&file.tree, &words, rows);
        }
    }
}
