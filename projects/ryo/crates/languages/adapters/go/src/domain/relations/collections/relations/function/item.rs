//! The `function` relation of the language: every `func` declaration at any depth, methods included; a function literal is no function.

use crate::domain::file_view::interface::FileViewServicePort;

use crate::domain::signatures::interface::SignaturesServicePort;
use ryo_language::FillItem;
use ryo_language::Function;

/// The reader the `parse` contract hands the `function` relation to, which reads its rows from a file's tree.
pub(super) struct FunctionItem<I, V, R> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Bound domain reader.
    reader: R,
}
impl<I, V, R> FunctionItem<I, V, R> {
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
    V: FileViewServicePort<I> + Send + Sync + 'static,
    R: SignaturesServicePort + Send + Sync + 'static,
> FillItem for FunctionItem<I, V, R>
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
            let words = self.views.words(words, file.scratch);
            for row in self.reader.function_rows(&file.tree, &words) { rows.write(row); }
        }
    }
}
