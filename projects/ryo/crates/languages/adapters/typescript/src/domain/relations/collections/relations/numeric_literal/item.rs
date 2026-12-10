//! TypeScript `numeric_literal` rows: the kind and value the parser decoded for each numeric literal, never its spelling.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::service::exactness_of;
use crate::domain::syntax::types::Kind;
use ryo_language::{PropertyText, TreeText as _};

/// Reads the `numeric-literal` rows of one TypeScript file from the numeric properties of its literals.
pub(crate) struct NumericLiteralItem;

// The engine fills `numeric-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    NumericLiteralItem => ryo_language::NumericLiteral, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::NumericLiteral as ryo_language::RelationsItem>::Row;
        for at in FileViewService.of_kinds(file, &[Kind::Node(Node::Literal)]) {
            let (PropertyText::Recorded(kind), PropertyText::Recorded(value)) = (
                file.table.property_of(at, NUMERIC_KIND),
                file.table.property_of(at, NUMERIC_VALUE),
            ) else {
                continue;
            };
            rows.write(Row {
                id: FileViewService.node_cell(file, at),
                kind: FileViewService.word(words, kind),
                value: FileViewService.word(words, value),
                exact_digits: exactness_of(
                    Some(kind),
                    Some(value),
                    FileViewService.written(file, at),
                ),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
