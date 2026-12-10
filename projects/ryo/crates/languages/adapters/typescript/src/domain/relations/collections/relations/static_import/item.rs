//! TypeScript `static_import` rows from its standard syntax tree: every import declaration, every dynamic `import(..)` and every call of
//! `require`, whose binding is unknown and whose module is unknown unless a string names it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::imports::interface::Imports as _;
use crate::domain::imports::service::ImportsService;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `static-import` rows of one TypeScript file from its syntax tree.
pub(crate) struct StaticImportItem;

// The engine fills `static-import` from the walked file: every row of the file, once.
ryo_language::fills! {
    StaticImportItem => ryo_language::StaticImport, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::StaticImport as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::ImportDeclaration),
                Kind::Node(Node::ImportExpression),
                Kind::Node(Node::CallExpression),
            ],
        ) {
            let Some(target) = ImportsService.import_source(file, &mut words, at) else {
                continue;
            };
            for binding in ImportsService.imports(file, at) {
                rows.write(Row {
                    occurrence: FileViewService.node_cell(file, at),
                    owner: ScopesService.owner(file, at),
                    binding: ImportsService.import_name(file, &mut words, binding),
                    target,
                    file: file.file,
                    span: FileViewService.span_at(file, at),
                });
            }
        }
    }
}
