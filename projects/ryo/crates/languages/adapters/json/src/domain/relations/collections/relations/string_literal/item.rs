//! The `string_literal` relation of the language: every string value, as the library decoded it,
//! in its place. The name of a member is a key, not a string literal: `entry` reads it.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ElementText, JsonFile};
use crate::domain::relations::constants::UNDECODED;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Flag, Missing, ReportText, StringLiteral, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct StringLiteralItem<I, V, W> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Syntax operations.
    view: V,
    /// JSON value and ordinal queries.
    values: W,
}

impl<I, V, W> StringLiteralItem<I, V, W> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V, values: W) -> Self {
        Self {
            instruments,
            view,
            values,
        }
    }
}

impl<I, V, W> FillItem for StringLiteralItem<I, V, W>
where
    I: Instruments,
    V: FileViewServicePort<I>,
    W: WalkedValuesServicePort<I>,
{
    type Instruments = I;
    type Relation = StringLiteral;
    type File<'a> = JsonFile<'a, I>;

    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <StringLiteral as RelationsItem>::Row;
            let syntax = file.syntax;
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::String))) {
                if self.values.keyness(&syntax, id) != Keyness::Other {
                    continue;
                }
                match self.view.decoded(&syntax, id) {
                    Some(value) => rows.write(Row {
                        occurrence: self.view.node_cell(&syntax, id),
                        owner: self.view.node_cell(&syntax, self.view.parent(&syntax, id)),
                        value: self.view.word(words, ElementText(value.0)),
                        file: syntax.file,
                        span: self.view.span_at(&syntax, id),
                        import: Flag::Lowered,
                    }),
                    None => rows.partial(ReportText::from(UNDECODED), Missing::Any),
                }
            }
        }
    }
}
