//! The `resolves` relation of the language: each identifier written as a type, with the `type` declaration of the file or the block
//! that binds it where it is written. A name qualified by a package (`pkg.Type`) and a type of another file of the package are not
//! resolved.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::relations::interface::ResolutionReaders;
use crate::domain::specs::interface::Specs as _;
use ryo_language::Resolves;

/// The reader the `parse` contract hands the `resolves` relation to, which reads its rows from a file's tree.
pub(crate) struct ResolvesItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ResolvesItem<I> => Resolves, file('f, GoFile<'f, I>) readers(readers: ResolutionReaders) |file, words, rows| {
        let words = readers.views().words(words, file.scratch);
        readers.specs().resolves_rows(&file.tree, &words, rows);
    }
}
