//! The `string_literal` relation of the language: every string value, as the library decoded it,
//! in its place. The name of a member is a key, not a string literal: `entry` reads it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{ElementText, FileViews, JsonFile};
use crate::domain::relations::constants::UNDECODED;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Flag, Missing, ReportText, StringLiteral, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct StringLiteralItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> StringLiteralItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for StringLiteralItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = StringLiteral;
    type File<'a> = JsonFile<'a, FileViews<I>, I>;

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
                if WalkedValuesService.keyness(&syntax, id) != Keyness::Other {
                    continue;
                }
                match FileViewService.decoded(&syntax, id) {
                    Some(value) => rows.write(Row {
                        occurrence: FileViewService.node_cell(&syntax, id),
                        owner: FileViewService.node_cell(&syntax, FileViewService.parent(&syntax, id)),
                        value: FileViewService.word(words, ElementText(value.0)),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, id),
                        import: Flag::Lowered,
                    }),
                    None => rows.partial(ReportText::from(UNDECODED), Missing::Any),
                }
            }
        }
    }
}
