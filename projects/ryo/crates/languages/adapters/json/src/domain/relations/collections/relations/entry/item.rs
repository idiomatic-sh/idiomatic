//! The `entry` relation of the language: every member of an object, with what its value is.
//! The key is the name of the member, decoded; the owner is the mapping the object is.
//! A member whose value is `null` has an entry of kind `null`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::{Entry, NO_SYMBOL, RelationsItem, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct EntryItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    EntryItem<I> => Entry, file('f, JsonFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        /// One row of the relation.
        type Row = <Entry as RelationsItem>::Row;
        let ModelledFile { model, syntax } = readers.values().modelled(file);
        for &at in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::String))) {
            if readers.values().keyness(&syntax, at) != Keyness::Key {
                continue;
            }
            let member = readers.view().parent(&syntax, at);
            let Some(value) = readers.values().value_of(&syntax, member) else {
                continue;
            };
            let Some(kind) = readers.values().value_kind(&syntax, value) else {
                continue;
            };
            let object = readers.view().parent(&syntax, member);
            rows.write(Row {
                decoded: readers.values().said(&syntax, words, value),
                key: readers.values().decoded_name(&syntax, words, at),
                kind,
                occurrence: readers.view().node_cell(&syntax, at),
                ordinal: readers.values().place(model, member),
                owner: readers.view().node_cell(&syntax, readers.values().mapping_id(&syntax, object)),
                file: syntax.file,
                span: readers.view().span_at(&syntax, at),
                text: readers.values().spanned(&syntax, words, value),
                boolean: readers.values().boolean(&syntax, value),
                integer: readers.values().integer(&syntax, value),
                float: readers.values().float(&syntax, words, value),
                datetime: NO_SYMBOL,
                radix: readers.values().radix(&syntax, value),
            });
        }
    }
}
