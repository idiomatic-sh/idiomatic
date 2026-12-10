//! TypeScript `call_argument` rows: each argument of a call or `new`, by its place among the arguments.

use crate::domain::arguments::interface::Arguments as _;
use crate::domain::arguments::service::ArgumentsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::Integer;

/// Reads the `call-argument` rows of one TypeScript file from its syntax tree.
pub(crate) struct CallArgumentItem;

// The engine fills `call-argument` from the walked file: every row of the file, once.
ryo_language::fills! {
    CallArgumentItem => ryo_language::CallArgument, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::CallArgument as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::CallExpression),
                Kind::Node(Node::NewExpression),
            ],
        ) {
            for (position, argument) in ArgumentsService.arguments_of(file, at).enumerate() {
                rows.write(Row {
                    call: FileViewService.node_cell(file, at),
                    position: Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                    expression: FileViewService.node_cell(file, argument),
                    passes: ArgumentsService.passed(file, &mut words, argument),
                    file: file.file,
                    span: FileViewService.span_at(file, argument),
                });
            }
        }
    }
}
