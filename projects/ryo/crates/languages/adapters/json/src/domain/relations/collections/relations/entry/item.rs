//! The `entry` relation of the language: every member of an object, with what its value is.
//! The key is the name of the member, decoded; the owner is the mapping the object is.
//! A member whose value is `null` has an entry of kind `null`.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use crate::domain::walked_values::types::{ElementValueKind, MemberValue};
use ryo_language::Entry;
use ryo_language::RelationsItem;
use ryo_language::Symbol;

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

ryo_language::fills! {
    EntryItem<I, V: FileViewServicePort<Instruments = I>, W: WalkedValuesServicePort<I>> => Entry,
    file<'f>(JsonFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <Entry as RelationsItem>::Row;
        let ModelledFile { model, syntax } = owner.values.modelled(file);
        for &at in &syntax.table[ryo_language::KindBits::from(Kind::Token(Token::String))] {
            if owner.values.keyness(&syntax, at) != Keyness::Key {
                continue;
            }
            let member = owner.view.parent(&syntax, at);
            let MemberValue::Present(value) = owner.values.value_of(&syntax, member) else {
                continue;
            };
            let ElementValueKind::Value(kind) = owner.values.value_kind(&syntax, value) else {
                continue;
            };
            let object = owner.view.parent(&syntax, member);
            rows.write(Row {
                decoded: owner.values.said(&syntax, words, value),
                key: owner.values.decoded_name(&syntax, words, at),
                kind,
                occurrence: owner.view.node_cell(&syntax, at),
                ordinal: owner.values.place(model, member),
                owner: owner.view.node_cell(&syntax, owner.values.mapping_id(&syntax, object)),
                file: syntax.file,
                span: owner.view.span_at(&syntax, at),
                text: owner.values.spanned(&syntax, words, value),
                boolean: owner.values.boolean(&syntax, value),
                integer: owner.values.integer(&syntax, value),
                float: owner.values.float(&syntax, words, value),
                datetime: Symbol::NO_SYMBOL,
                radix: owner.values.radix(&syntax, value),
            });
        }
    }
}
