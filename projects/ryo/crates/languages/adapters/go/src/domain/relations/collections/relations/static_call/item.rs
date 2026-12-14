//! The `static_call` relation of the language: every call, by the dotted name it calls; a callee that is no dotted name has the unknown
//! value of a dynamic callee. A call of a type written out (`[]byte(s)`) converts, and has no row.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::go_names::interface::WriteNames;
use ryo_language::FillItem;
use ryo_language::StaticCall;

/// The reader the `parse` contract hands the `static_call` relation to, which reads its rows from a file's tree.
pub(super) struct StaticCallItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> StaticCallItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: WriteNames + Send + Sync + 'static> FillItem
    for StaticCallItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = StaticCall;
    ryo_language::fills! {
        method StaticCallItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::StaticCallRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.static_call_rows(&file.tree, &words, rows);
        }
    }
}
