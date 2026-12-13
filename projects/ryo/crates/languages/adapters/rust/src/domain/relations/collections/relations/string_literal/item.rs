//! The `string_literal` relation of the language: a string literal with its escapes read, in its place; one in the arguments of a
//! standard macro whose arguments are expressions is read there too, and so is a string written on its own in an attribute's
//! arguments, a `cfg` predicate or an ABI. The file a `#[path = "…"]` names is an import specifier.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::string_literals::interface::StringLiterals as _;
use crate::domain::string_literals::service::StringLiteralsService;
use ryo_language::{Dictionary, Rows, StringLiteral, StringLiteralRow};

/// The reader implementing the `string_literal` relation's rows.
pub(crate) struct StringLiteralItem;

impl RustFill for StringLiteralItem {
    type Relation = StringLiteral;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<StringLiteralItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method StringLiteralItem, kit => view;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<StringLiteralRow>,
        ) {
            StringLiteralsService::new(kit).string_literal_rows(view.split(file), words, rows);
        }
    }
}
