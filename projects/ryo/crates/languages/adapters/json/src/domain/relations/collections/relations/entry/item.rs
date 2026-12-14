//! The `entry` relation of the language: every member of an object, with what its value is.
//! The key is the name of the member, decoded; the owner is the mapping the object is.
//! A member whose value is `null` has an entry of kind `null`.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, JsonFile, ModelledFile};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Entry, NO_SYMBOL, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct EntryItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> EntryItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for EntryItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Entry;
    type File<'a> = JsonFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method EntryItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <Entry as RelationsItem>::Row;
            let ModelledFile { model, syntax } = WalkedValuesService.modelled(file);
            for &at in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::String))) {
                if WalkedValuesService.keyness(&syntax, at) != Keyness::Key {
                    continue;
                }
                let member = FileViewService.parent(&syntax, at);
                let Some(value) = WalkedValuesService.value_of(&syntax, member) else {
                    continue;
                };
                let Some(kind) = WalkedValuesService.value_kind(&syntax, value) else {
                    continue;
                };
                let object = FileViewService.parent(&syntax, member);
                rows.write(Row {
                    decoded: WalkedValuesService.said(&syntax, words, value),
                    key: WalkedValuesService.decoded_name(&syntax, words, at),
                    kind,
                    occurrence: FileViewService.node_cell(&syntax, at),
                    ordinal: WalkedValuesService.place(model, member),
                    owner: FileViewService.node_cell(&syntax, WalkedValuesService.mapping_id(&syntax, object)),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, at),
                    text: WalkedValuesService.spanned(&syntax, words, value),
                    boolean: WalkedValuesService.boolean(&syntax, value),
                    integer: WalkedValuesService.integer(&syntax, value),
                    float: WalkedValuesService.float(&syntax, words, value),
                    datetime: NO_SYMBOL,
                    radix: WalkedValuesService.radix(&syntax, value),
                });
            }
        }
    }
}
