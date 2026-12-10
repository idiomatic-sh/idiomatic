//! TypeScript inherits rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `inherits` rows of one TypeScript file from its syntax tree.
pub(crate) struct InheritsItem;

// The engine fills `inherits` from the walked file: every row of the file, once.
ryo_language::fills! {
    InheritsItem => ryo_language::Inherits, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Inherits as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::ClassDeclaration),
                Kind::Node(Node::ClassExpression),
                Kind::Node(Node::TSInterfaceDeclaration),
            ],
        ) {
            for base in NameFactsService.bases(file, at) {
                rows.write(Row {
                    occurrence: FileViewService.node_cell(file, base),
                    declaration: FileViewService.node_cell(file, at),
                    target: NameFactsService.target(file, &mut words, base),
                    file: file.file,
                    span: FileViewService.span_at(file, base),
                });
            }
        }
    }
}
