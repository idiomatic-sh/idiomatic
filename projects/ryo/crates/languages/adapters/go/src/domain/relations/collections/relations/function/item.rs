//! The `function` relation of the language: every `func` declaration at any depth, methods included; a function literal is no function.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::signatures::interface::WriteSignatures;
use ryo_language::FillItem;
use ryo_language::Function;

/// The reader the `parse` contract hands the `function` relation to, which reads its rows from a file's tree.
pub(super) struct FunctionItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> FunctionItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: WriteSignatures + Send + Sync + 'static> FillItem
    for FunctionItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Function;
    ryo_language::fills! {
        method FunctionItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::FunctionRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.function_rows(&file.tree, &words, rows);
        }
    }
}
