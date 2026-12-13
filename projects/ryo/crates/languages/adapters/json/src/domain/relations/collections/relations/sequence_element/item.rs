//! The `sequence_element` relation of the language: every value of an array, in its place,
//! `null` included (kind `null`).

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValues as _;
use ryo_language::{NO_SYMBOL, RelationsItem, SequenceElement, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct SequenceElementItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SequenceElementItem<I> => SequenceElement, file('f, JsonFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        /// One row of the relation.
        type Row = <SequenceElement as RelationsItem>::Row;
        let ModelledFile { model, syntax } = readers.values().modelled(file);
        for element in [
            Kind::Token(Token::String),
            Kind::Token(Token::Number),
            Kind::Token(Token::True),
            Kind::Token(Token::False),
            Kind::Token(Token::Null),
            Kind::Node(Node::Object),
            Kind::Node(Node::Array),
        ] {
            for &at in syntax.table.ids_of_kind(kind_bits(element)) {
                let container = readers.view().parent(&syntax, at);
                if readers.view().kind(&syntax, container) != Kind::Node(Node::Array) {
                    continue;
                }
                let Some(kind) = readers.values().value_kind(&syntax, at) else {
                    continue;
                };
                rows.write(Row {
                    decoded: readers.values().said(&syntax, words, at),
                    kind,
                    occurrence: readers.view().node_cell(&syntax, at),
                    ordinal: readers.values().place(model, at),
                    owner: readers.view().node_cell(&syntax, readers.values().holder(&syntax, container)),
                    file: syntax.file,
                    span: readers.view().span_at(&syntax, at),
                    text: readers.values().spanned(&syntax, words, at),
                    boolean: readers.values().boolean(&syntax, at),
                    integer: readers.values().integer(&syntax, at),
                    float: readers.values().float(&syntax, words, at),
                    datetime: NO_SYMBOL,
                    radix: readers.values().radix(&syntax, at),
                });
            }
        }
    }
}
