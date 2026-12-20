//! The `string_literal` relation of the language: every string value, as the library decoded it,
//! in its place. The name of a member is a key, not a string literal: `entry` reads it.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedToken, ElementText, JsonFile};
use crate::domain::syntax::constants::UNDECODED;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Flag;
use ryo_language::Missing;
use ryo_language::RelationsItem;
use ryo_language::ReportText;
use ryo_language::StringLiteral;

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

ryo_language::fills! {
    StringLiteralItem<I, V: FileViewServicePort<Instruments = I>, W: WalkedValuesServicePort<I>> => StringLiteral,
    file<'f>(JsonFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <StringLiteral as RelationsItem>::Row;
        let syntax = file.syntax;
        for &id in &syntax.table[ryo_language::KindBits::from(Kind::Token(Token::String))] {
            if owner.values.keyness(&syntax, id) != Keyness::Other {
                continue;
            }
            match owner.view.decoded(&syntax, id) {
                DecodedToken::Recorded(value) => rows.write(Row {
                    occurrence: owner.view.node_cell(&syntax, id),
                    owner: owner.view.node_cell(&syntax, owner.view.parent(&syntax, id)),
                    value: owner.view.word(words, ElementText(value.0)),
                    file: syntax.file,
                    span: owner.view.span_at(&syntax, id),
                    import: Flag::Lowered,
                }),
                DecodedToken::Unrecorded => rows.partial(ReportText::from(UNDECODED), Missing::Any),
            }
        }
    }
}
