//! The `sequence_element` relation of the language: every value of an array, and every member of an array of tables, in its place:
//! the two spellings of a sequence give the same rows.

use crate::domain::file_view::types::TomlFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::SequenceElement;

/// The filler of the `sequence_element` relation, which reads its rows from a file's tree.
pub(crate) struct SequenceElementItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SequenceElementItem<I> => SequenceElement, file('f, TomlFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        let document = readers.documents().modelled(file);
        readers.values().sequence_element_rows(document, words, rows);
    }
}
