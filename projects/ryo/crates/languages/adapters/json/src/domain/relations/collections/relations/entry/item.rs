//! The `entry` relation of the language: every member of an object, with what its value is.
//! The key is the name of the member, decoded; the owner is the mapping the object is.
//! A member whose value is `null` has an entry of kind `null`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Entry, NO_SYMBOL, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct EntryItem<I, V, W> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Syntax operations.
    view: V,
    /// JSON value and ordinal queries.
    values: W,
}

impl<I, V, W> EntryItem<I, V, W> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V, values: W) -> Self {
        Self {
            instruments,
            view,
            values,
        }
    }
}

impl<I, V, W> FillItem for EntryItem<I, V, W>
where
    I: Instruments,
    V: FileViewServicePort<I>,
    W: WalkedValuesServicePort<I>,
{
    type Instruments = I;
    type Relation = Entry;
    type File<'a> = JsonFile<'a, I>;

    ryo_language::fills! {
        method EntryItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <Entry as RelationsItem>::Row;
            let ModelledFile { model, syntax } = self.values.modelled(file);
            for &at in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::String))) {
                if self.values.keyness(&syntax, at) != Keyness::Key {
                    continue;
                }
                let member = self.view.parent(&syntax, at);
                let Some(value) = self.values.value_of(&syntax, member) else {
                    continue;
                };
                let Some(kind) = self.values.value_kind(&syntax, value) else {
                    continue;
                };
                let object = self.view.parent(&syntax, member);
                rows.write(Row {
                    decoded: self.values.said(&syntax, words, value),
                    key: self.values.decoded_name(&syntax, words, at),
                    kind,
                    occurrence: self.view.node_cell(&syntax, at),
                    ordinal: self.values.place(model, member),
                    owner: self.view.node_cell(&syntax, self.values.mapping_id(&syntax, object)),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, at),
                    text: self.values.spanned(&syntax, words, value),
                    boolean: self.values.boolean(&syntax, value),
                    integer: self.values.integer(&syntax, value),
                    float: self.values.float(&syntax, words, value),
                    datetime: NO_SYMBOL,
                    radix: self.values.radix(&syntax, value),
                });
            }
        }
    }
}
