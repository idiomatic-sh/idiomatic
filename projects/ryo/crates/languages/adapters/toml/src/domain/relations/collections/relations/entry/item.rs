//! The `entry` relation of the language: every key of a document, with what its value is. A key is written once, where it first
//! opens its mapping or where it is the last part of a key-value: a header or a dotted key that says a key again writes no second
//! entry, and the restated key stays in `syntax_tree` as written. A key-value whose value TOML cannot read keeps its entry, and the
//! relation says the value is read in part.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{ModelledFile, TomlWalk};
use crate::domain::model::types::Readability;
use crate::domain::relations::constants::UNREADABLE_VALUE;
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_documents::service::WalkedDocumentsService;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Entry, EntryRow, Missing, NO_SYMBOL, ReportText, ValueKind};

/// The filler of the `entry` relation, which reads its rows from a file's tree.
pub(crate) struct EntryItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    EntryItem<I> => Entry, walk(TomlWalk<(), I>) |file, words, rows| {
        let ModelledFile { model, syntax } = WalkedDocumentsService.modelled(file);
        for fact in &model.entries {
            let value = fact.value;
            if fact.readability == Readability::Unreadable {
                rows.partial(ReportText::from(UNREADABLE_VALUE), Missing::Any);
            }
            let text = value.map_or(NO_SYMBOL, |at| WalkedValuesService.spanned(&syntax, words, at));
            rows.write(EntryRow {
                decoded: WalkedValuesService.said(&syntax, words, value),
                key: WalkedValuesService.key_name(&syntax, words, fact.occurrence),
                kind: fact.kind,
                occurrence: FileViewService.node_cell(&syntax, fact.occurrence),
                ordinal: fact.ordinal,
                owner: FileViewService.node_cell(&syntax, fact.owner),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, fact.occurrence),
                text,
                boolean: WalkedValuesService.boolean(&syntax, value),
                integer: WalkedValuesService.integer(&syntax, value),
                float: WalkedValuesService.decoded_as(&syntax, words, value, ValueKind::Float),
                datetime: WalkedValuesService.decoded_as(&syntax, words, value, ValueKind::Datetime),
                radix: WalkedValuesService.radix(&syntax, value),
            });
        }
    }
}
