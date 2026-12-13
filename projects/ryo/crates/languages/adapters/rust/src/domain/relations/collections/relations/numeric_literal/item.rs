//! The `numeric_literal` relation of the language: the kind and value of each numeric literal, never its spelling; one in the
//! arguments of a standard macro whose arguments are expressions is read there too. A sign is not part of the literal.

use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::numeric_literals::interface::{NumericLiterals as _, WriteNumbers as _};
use crate::domain::numeric_literals::service::NumericLiteralsService;
use ryo_language::{Dictionary, NumericLiteral, NumericLiteralRow, Rows};

/// The reader implementing the `numeric_literal` relation's rows.
pub(crate) struct NumericLiteralItem;

impl RustFill for NumericLiteralItem {
    type Relation = NumericLiteral;

    ryo_language::fills! {
        method NumericLiteralItem, kit;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<NumericLiteralRow>,
        ) {
            NumericLiteralsService.writer(kit).numeric_literal_rows(FileViewService.split(file), words, rows);
        }
    }
}
