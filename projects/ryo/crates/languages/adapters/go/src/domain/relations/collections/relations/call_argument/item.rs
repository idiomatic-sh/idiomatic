//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments. A call of a type written
//! out converts, and has no row, as it has none of `static_call`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::go_names::interface::WriteNames;
use ryo_language::CallArgument;
use ryo_language::FillItem;

/// The reader the `parse` contract hands the `call_argument` relation to, which reads its rows from a file's tree.
pub(super) struct CallArgumentItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> CallArgumentItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: WriteNames + Send + Sync + 'static> FillItem
    for CallArgumentItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = CallArgument;
    ryo_language::fills! {
        method CallArgumentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.call_argument_rows(&file.tree, &words, rows);
        }
    }
}
