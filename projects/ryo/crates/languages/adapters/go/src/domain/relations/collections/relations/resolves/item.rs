//! The `resolves` relation of the language: each identifier written as a type, with the `type` declaration of the file or the block
//! that binds it where it is written. A name qualified by a package (`pkg.Type`) and a type of another file of the package are not
//! resolved.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use crate::domain::specs::interface::Specs as _;
use crate::domain::specs::interface::WriteResolutions as _;
use crate::domain::specs::service::SpecsService;
use ryo_language::Resolves;

/// The reader the `parse` contract hands the `resolves` relation to, which reads its rows from a file's tree.
pub(crate) struct ResolvesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ResolvesItem<I> => Resolves, file('f, GoFile<'f, I>) |file, words, rows, kit| {
        let words = FileViewService.words(words, file.scratch);
        SpecsService.writer(kit).resolves_rows(&file.tree, &words, rows);
    }
}
