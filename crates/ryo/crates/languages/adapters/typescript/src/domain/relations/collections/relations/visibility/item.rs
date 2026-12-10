//! TypeScript visibility rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::visibilities::interface::Visibilities as _;
use crate::domain::visibilities::service::VisibilitiesService;

/// Reads the `visibility` rows of one TypeScript file from its syntax tree.
pub(crate) struct VisibilityItem;

// The engine fills `visibility` from the walked file: every row of the file, once.
ryo_language::fills! {
    VisibilityItem => ryo_language::Visibility, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Visibility as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::ExportNamedDeclaration),
                Kind::Node(Node::ExportDefaultDeclaration),
                Kind::Node(Node::MethodDefinition),
                Kind::Node(Node::PropertyDefinition),
                Kind::Node(Node::AccessorProperty),
            ],
        ) {
            for visible in VisibilitiesService.visible(file, at) {
                rows.write(Row {
                    occurrence: FileViewService.node_cell(file, visible.occurrence),
                    declaration: FileViewService.node_cell(file, visible.declaration),
                    text: VisibilitiesService.written(file, &mut words, &visible),
                    file: file.file,
                    span: VisibilitiesService.span(&visible),
                });
            }
        }
    }
}
