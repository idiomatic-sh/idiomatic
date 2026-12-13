//! The `numeric_literal` relation of the language: the kind and value of each numeric literal, never its spelling; one in the
//! arguments of a standard macro whose arguments are expressions is read there too. A sign is not part of the literal.

use crate::domain::file_view::interface::WriteNumbers as _;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Dictionary, NumericLiteral, NumericLiteralRow, Rows};

/// The reader implementing the `numeric_literal` relation's rows.
pub(crate) struct NumericLiteralItem;

impl RustFill for NumericLiteralItem {
    type Relation = NumericLiteral;
}

impl<I: ryo_language::Instruments, V: ReadFile, W> RustFillRows<NumericLiteralItem>
    for FileViewService<I, V, W>
{
    ryo_language::fills! {
        method NumericLiteralItem => view;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<NumericLiteralRow>,
        ) {
            view.numeric_literal_rows(view.split(file), words, rows);
        }
    }
}
