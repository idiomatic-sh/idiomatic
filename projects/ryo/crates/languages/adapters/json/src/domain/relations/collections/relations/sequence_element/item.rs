//! The `sequence_element` relation of the language: every value of an array, in its place,
//! `null` included (kind `null`).

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, JsonFile, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{NO_SYMBOL, SequenceElement, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct SequenceElementItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> SequenceElementItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for SequenceElementItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = SequenceElement;
    type File<'a> = JsonFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method SequenceElementItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <SequenceElement as RelationsItem>::Row;
            let ModelledFile { model, syntax } = WalkedValuesService.modelled(file);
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
                    let container = FileViewService.parent(&syntax, at);
                    if FileViewService.kind(&syntax, container) != Kind::Node(Node::Array) {
                        continue;
                    }
                    let Some(kind) = WalkedValuesService.value_kind(&syntax, at) else {
                        continue;
                    };
                    rows.write(Row {
                        decoded: WalkedValuesService.said(&syntax, words, at),
                        kind,
                        occurrence: FileViewService.node_cell(&syntax, at),
                        ordinal: WalkedValuesService.place(model, at),
                        owner: FileViewService.node_cell(&syntax, WalkedValuesService.holder(&syntax, container)),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, at),
                        text: WalkedValuesService.spanned(&syntax, words, at),
                        boolean: WalkedValuesService.boolean(&syntax, at),
                        integer: WalkedValuesService.integer(&syntax, at),
                        float: WalkedValuesService.float(&syntax, words, at),
                        datetime: NO_SYMBOL,
                        radix: WalkedValuesService.radix(&syntax, at),
                    });
                }
            }
        }
    }
}
