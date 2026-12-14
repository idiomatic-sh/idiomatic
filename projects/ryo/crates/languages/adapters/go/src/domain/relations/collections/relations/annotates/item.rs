//! The `annotates` relation of the language: the type of each named parameter, result, receiver and field, and of each name a `var` or
//! `const` gives a type, as written; for what has no name (a result of a type alone), the type of the field.

use crate::domain::file_view::interface::FileViewServicePort;

use crate::domain::definitions::interface::Definitions;
use ryo_language::Annotates;
use ryo_language::FillItem;

/// The reader the `parse` contract hands the `annotates` relation to, which reads its rows from a file's tree.
pub(super) struct AnnotatesItem<I, V, R> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Bound domain reader.
    reader: R,
}
impl<I, V, R> AnnotatesItem<I, V, R> {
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
> FillItem for AnnotatesItem<I, V, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Annotates;
    ryo_language::fills! {
        method AnnotatesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::AnnotatesRow>,
        ) {
            let words = self.views.words(words, file.scratch);
            self.reader.annotates_rows(&file.tree, &words, rows);
        }
    }
}
