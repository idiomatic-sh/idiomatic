//! The `mapping` relation of the language: every logical table of a document, once, by the element that first opens it: the root
//! for the document's own table, a header, an array table member, an inline table, or the part of a key that implies it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{ModelledFile, TomlFile};
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use ryo_language::{Mapping, MappingRow};

/// The filler of the `mapping` relation, which reads its rows from a file's tree.
pub(crate) struct MappingItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    MappingItem<I> => Mapping, file('f, TomlFile<'f, I>) readers(readers: ReadFile) |file, _words, rows| {
        let view = readers.view();
        let ModelledFile { model, syntax } = readers.documents().modelled(file);
        for fact in &model.mappings {
            rows.write(MappingRow {
                id: view.node_cell(&syntax, fact.id),
                kind: fact.kind,
                ordinal: fact.ordinal,
                owner: view.node_cell(&syntax, fact.owner),
                file: syntax.file,
            });
        }
    }
}
