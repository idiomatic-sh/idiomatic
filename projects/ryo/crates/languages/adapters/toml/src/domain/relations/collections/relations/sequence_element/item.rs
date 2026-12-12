//! The `sequence_element` relation of the language: every value of an array, and every member of an array of tables, in its place:
//! the two spellings of a sequence give the same rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{ModelledFile, TomlWalk};
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_documents::service::WalkedDocumentsService;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{SequenceElement, SequenceElementRow, ValueKind};

/// The filler of the `sequence_element` relation, which reads its rows from a file's tree.
pub(crate) struct SequenceElementItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SequenceElementItem<I> => SequenceElement, walk(TomlWalk<(), I>) |file, words, rows| {
        let ModelledFile { model, syntax } = WalkedDocumentsService.modelled(file);
        for fact in &model.elements {
            let at = Some(fact.occurrence);
            rows.write(SequenceElementRow {
                decoded: WalkedValuesService.said(&syntax, words, at),
                kind: fact.kind,
                occurrence: FileViewService.node_cell(&syntax, fact.occurrence),
                ordinal: fact.ordinal,
                owner: FileViewService.node_cell(&syntax, fact.owner),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, fact.occurrence),
                text: WalkedValuesService.spanned(&syntax, words, fact.occurrence),
                boolean: WalkedValuesService.boolean(&syntax, at),
                integer: WalkedValuesService.integer(&syntax, at),
                float: WalkedValuesService.decoded_as(&syntax, words, at, ValueKind::Float),
                datetime: WalkedValuesService.decoded_as(&syntax, words, at, ValueKind::Datetime),
                radix: WalkedValuesService.radix(&syntax, at),
            });
        }
    }
}
