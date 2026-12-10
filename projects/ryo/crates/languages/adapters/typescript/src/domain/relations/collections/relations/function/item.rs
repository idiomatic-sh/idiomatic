//! TypeScript function rows from its standard syntax tree.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::scopes::types::Declaredness;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `function` rows of one TypeScript file from its syntax tree.
pub(crate) struct FunctionItem;

// The engine fills `function` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionItem => ryo_language::Function, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Function as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::FunctionDeclaration),
                Kind::Node(Node::FunctionExpression),
                Kind::Node(Node::TSDeclareFunction),
                Kind::Node(Node::TSEmptyBodyFunctionExpression),
            ],
        ) {
            if ScopesService.function_form(file, at) == Declaredness::Expression {
                continue;
            }
            rows.write(Row {
                id: FileViewService.node_cell(file, at),
                name: ScopesService.function_name(file, &mut words, at),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
