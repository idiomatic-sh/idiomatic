//! The `sequence_element` relation of the language: every value of an array, in its place,
//! `null` included (kind `null`).

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{JsonFile, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{NO_SYMBOL, SequenceElement, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct SequenceElementItem<I, V, W> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Syntax operations.
    view: V,
    /// JSON value and ordinal queries.
    values: W,
}

impl<I, V, W> SequenceElementItem<I, V, W> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V, values: W) -> Self {
        Self {
            instruments,
            view,
            values,
        }
    }
}

impl<I, V, W> FillItem for SequenceElementItem<I, V, W>
where
    I: Instruments,
    V: FileViewServicePort<I>,
    W: WalkedValuesServicePort<I>,
{
    type Instruments = I;
    type Relation = SequenceElement;
    type File<'a> = JsonFile<'a, I>;

    ryo_language::fills! {
        method SequenceElementItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <SequenceElement as RelationsItem>::Row;
            let ModelledFile { model, syntax } = self.values.modelled(file);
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
                    let container = self.view.parent(&syntax, at);
                    if self.view.kind(&syntax, container) != Kind::Node(Node::Array) {
                        continue;
                    }
                    let Some(kind) = self.values.value_kind(&syntax, at) else {
                        continue;
                    };
                    rows.write(Row {
                        decoded: self.values.said(&syntax, words, at),
                        kind,
                        occurrence: self.view.node_cell(&syntax, at),
                        ordinal: self.values.place(model, at),
                        owner: self.view.node_cell(&syntax, self.values.holder(&syntax, container)),
                        file: syntax.file,
                        span: self.view.span_at(&syntax, at),
                        text: self.values.spanned(&syntax, words, at),
                        boolean: self.values.boolean(&syntax, at),
                        integer: self.values.integer(&syntax, at),
                        float: self.values.float(&syntax, words, at),
                        datetime: NO_SYMBOL,
                        radix: self.values.radix(&syntax, at),
                    });
                }
            }
        }
    }
}
