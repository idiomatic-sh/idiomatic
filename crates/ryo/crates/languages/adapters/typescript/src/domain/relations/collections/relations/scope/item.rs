//! TypeScript scope rows from its standard syntax tree.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::scopes::types::LexicalScope;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `scope` rows of one TypeScript file from its syntax tree.
pub(crate) struct ScopeItem;

// The engine fills `scope` from the walked file: every row of the file, once.
ryo_language::fills! {
    ScopeItem => ryo_language::Scope, walk(TypeScriptWalk) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Scope as ryo_language::RelationsItem>::Row;
        let file = &*file;
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::Program),
                Kind::Node(Node::FunctionDeclaration),
                Kind::Node(Node::FunctionExpression),
                Kind::Node(Node::ArrowFunctionExpression),
                Kind::Node(Node::ClassDeclaration),
                Kind::Node(Node::ClassExpression),
                Kind::Node(Node::TSDeclareFunction),
                Kind::Node(Node::TSEmptyBodyFunctionExpression),
                Kind::Node(Node::TSModuleDeclaration),
                Kind::Node(Node::TSModuleBlock),
                Kind::Node(Node::BlockStatement),
                Kind::Node(Node::CatchClause),
                Kind::Node(Node::ForStatement),
                Kind::Node(Node::ForInStatement),
                Kind::Node(Node::ForOfStatement),
                Kind::Node(Node::StaticBlock),
            ],
        ) {
            if ScopesService.opens(SyntaxReadingService.kind(file, at)) != LexicalScope::Opens {
                continue;
            }
            rows.write(Row {
                parent: FileViewService.node_cell(file, ScopesService.enclosing(file, at)),
                child: FileViewService.node_cell(file, at),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
