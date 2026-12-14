//! The `resolves` relation of the language: each identifier written as a type, with the `type` declaration of the file or the block
//! that binds it where it is written. A name qualified by a package (`pkg.Type`) and a type of another file of the package are not
//! resolved.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::specs::interface::WriteResolutions;
use ryo_language::FillItem;
use ryo_language::Resolves;

/// The reader the `parse` contract hands the `resolves` relation to, which reads its rows from a file's tree.
pub(super) struct ResolvesItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> ResolvesItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: WriteResolutions + Send + Sync + 'static> FillItem
    for ResolvesItem<I, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Resolves;
    ryo_language::fills! {
        method ResolvesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::ResolvesRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.resolves_rows(&file.tree, &words, rows);
        }
    }
}
