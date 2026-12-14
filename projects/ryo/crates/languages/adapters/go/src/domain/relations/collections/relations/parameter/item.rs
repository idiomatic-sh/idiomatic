//! The `parameter` relation of the language: the receiver of a method, each parameter of a function, a method or a function literal,
//! and each of its named results, each in its place in its list. A parameter the declaration does not name has the unknown value of
//! that for its name.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::signatures::interface::WriteSignatures;
use ryo_language::FillItem;
use ryo_language::Parameter;

/// The reader the `parse` contract hands the `parameter` relation to, which reads its rows from a file's tree.
pub(super) struct ParameterItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> ParameterItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: WriteSignatures + Send + Sync + 'static> FillItem
    for ParameterItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Parameter;
    ryo_language::fills! {
        method ParameterItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.parameter_rows(&file.tree, &words, rows);
        }
    }
}
