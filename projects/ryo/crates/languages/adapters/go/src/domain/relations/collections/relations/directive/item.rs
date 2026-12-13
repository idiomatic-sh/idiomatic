//! The `directive` relation of the language: every build constraint line of a file's header, `//go:build` and `// +build`, by its kind
//! and its expression, as `go/build` reads them.

use crate::domain::constraints::interface::Constraints as _;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::relations::interface::ReadViewsConstraints;
use ryo_language::Directive;

/// The reader the `parse` contract hands the `directive` relation to, which reads its rows from a file's tree.
pub(crate) struct DirectiveItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    DirectiveItem<I> => Directive, file('f, GoFile<'f, I>) readers(readers: ReadViewsConstraints) |file, words, rows| {
        let words = readers.views().words(words, file.scratch);
        readers.constraints().directive_rows(&file.tree, &words, rows);
    }
}
