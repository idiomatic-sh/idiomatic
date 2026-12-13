//! The `assigns` relation of the language: the string whose value is known that `=`, `:=`, `var` or `const` binds to a name, linked to
//! the name and the string, owned by the function it is in or the file's start. Each name is paired with the value at its place.

use crate::domain::definitions::interface::Definitions as _;
use crate::domain::definitions::service::DefinitionsService;
use crate::domain::file_view::types::GoFile;
use ryo_language::Assigns;

/// The reader the `parse` contract hands the `assigns` relation to, which reads its rows from a file's tree.
pub(crate) struct AssignsItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    AssignsItem<I> => Assigns, file('f, GoFile<'f, I>) |file, _words, rows, kit| {
        DefinitionsService::new(kit).assigns_rows(&file.tree, rows);
    }
}
